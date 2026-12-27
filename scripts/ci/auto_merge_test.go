//go:build !windows

// scripts/ci/auto-merge.sh and the two workflow lines of work item 574 (ADR 0052).
//
// auto-merge.yml merges a labelled pull request on the reviewer agent's approval with a classic token that the
// `master` ruleset lets bypass its required checks, so the script's wait is the gate. These tests run the script
// for real against a stand-in `gh` that answers each question from recorded GitHub answers through a real `jq`
// and the script's own filter: the base branch's rules, the pull request's head (one answer per call, so it can
// move while the script waits), and the check runs of the commit asked about (one answer per call, so a check
// can end while it waits). What a real pull request cannot show at will, a push landing between an approval and
// its merge, is shown here: the script asks about the approved commit, never the head, and merges with
// `--match-head-commit` on it, which GitHub refuses once the head is another.
package ci_test

import (
	"encoding/json"
	"errors"
	"os"
	"os/exec"
	"path/filepath"
	"strconv"
	"strings"
	"testing"

	"github.com/appshapes/brigade/internal/testutil"
)

const (
	autoMergeScriptRel = "scripts/ci/auto-merge.sh"
	autoMergeSha       = "1111111111111111111111111111111111111111"
	autoMergeMoved     = "2222222222222222222222222222222222222222"
)

// autoMergeRules is the shape `rules/branches/master` answered on 2026-12-14, a deletion rule added so that the
// filter has another rule to pass over.
const autoMergeRules = `[{"type":"deletion","ruleset_id":1},{"type":"required_status_checks","parameters":{"do_not_enforce_on_create":true,"required_status_checks":[{"context":"fast"},{"context":"lint"},{"context":"supabase"},{"context":"e2e"},{"context":"server"}],"strict_required_status_checks_policy":false},"ruleset_id":22773942}]`

// autoMergeStub is the stand-in `gh`: `api …/rules/…` and `api …/check-runs…` run the call's `--jq` filter
// through jq over the recorded answer (the check runs' answers are taken in turn, the last one again once they
// run out), `pr view` prints the next head, and `pr merge` exits with the code in merge.code.
const autoMergeStub = `#!/bin/sh
d=$STUB_DIR
printf 'gh %s\n' "$*" >> "$d/gh.log"
eval "filter=\${$#}"
next() {
  n=$(cat "$d/$1.n" 2>/dev/null || echo 0); n=$((n + 1)); echo "$n" > "$d/$1.n"
  total=$(ls "$d" | grep -c "^$1\.[0-9]*\.json$")
  [ "$n" -le "$total" ] || n=$total
  printf '%s/%s.%s.json' "$d" "$1" "$n"
}
case "$1 $2" in
  "api repos/example/brigade/rules/branches/master") jq -r "$filter" "$d/rules.json" ;;
  "api repos/example/brigade/commits/"*) jq -r "$filter" "$(next runs)" ;;
  "pr view") jq -r . "$(next head)" ;;
  "pr merge") exit "$(cat "$d/merge.code")" ;;
  *) echo "the stand-in gh has no answer for: $*" >&2; exit 1 ;;
esac
`

type autoMergeCase struct {
	rules string     // the rules answer
	heads []string   // the head each `pr view` answers, in turn
	runs  [][]string // each check-runs answer, as "name status conclusion" triples
	merge int        // the exit code of `pr merge`
	env   []string
}

type autoMergeRun struct {
	code           int
	stdout, stderr string
	log            []string
}

// allGreen is every required check passed, beside a job of the same workflow that was skipped and one that
// failed but is not required: neither may decide the verdict.
var allGreen = []string{"fast completed success", "lint completed success", "supabase completed success",
	"e2e completed skipped", "server completed neutral", "windows completed failure", "deploy-staging completed skipped"}

func withRun(runs []string, name, state string) []string {
	out := make([]string, 0, len(runs))
	for _, r := range runs {
		if strings.HasPrefix(r, name+" ") {
			if state == "" {
				continue
			}
			r = name + " " + state
		}
		out = append(out, r)
	}
	return out
}

func checkRunsJSON(t *testing.T, runs []string) []byte {
	t.Helper()
	type run struct {
		Name       string  `json:"name"`
		Status     string  `json:"status"`
		Conclusion *string `json:"conclusion"`
	}
	var all []run
	for _, r := range runs {
		f := strings.Fields(r)
		one := run{Name: f[0], Status: f[1]}
		if f[2] != "null" {
			one.Conclusion = &f[2]
		}
		all = append(all, one)
	}
	b, err := json.Marshal(map[string]any{"total_count": len(all), "check_runs": all})
	if err != nil {
		t.Fatal(err)
	}
	return b
}

func runAutoMerge(t *testing.T, script string, tc autoMergeCase, args ...string) autoMergeRun {
	t.Helper()
	if _, err := exec.LookPath("jq"); err != nil {
		t.Skip("jq is not on PATH")
	}
	dir := t.TempDir()
	bin := filepath.Join(dir, "bin")
	stub := filepath.Join(dir, "stub")
	for _, d := range []string{bin, stub} {
		if err := os.MkdirAll(d, 0o700); err != nil {
			t.Fatal(err)
		}
	}
	testutil.WriteExecutable(t, filepath.Join(bin, "gh"), []byte(autoMergeStub))
	write := func(name string, b []byte) {
		if err := os.WriteFile(filepath.Join(stub, name), b, 0o600); err != nil {
			t.Fatal(err)
		}
	}
	if tc.rules == "" {
		tc.rules = autoMergeRules
	}
	write("rules.json", []byte(tc.rules))
	for i, h := range tc.heads {
		write("head."+strconv.Itoa(i+1)+".json", []byte(strconv.Quote(h)))
	}
	for i, r := range tc.runs {
		write("runs."+strconv.Itoa(i+1)+".json", checkRunsJSON(t, r))
	}
	write("merge.code", []byte(strconv.Itoa(tc.merge)))
	write("gh.log", nil)

	//nolint:gosec // G204: the repository's own script, with arguments this test wrote.
	cmd := exec.CommandContext(t.Context(), "/bin/sh", append([]string{script}, args...)...)
	cmd.Env = append([]string{
		"PATH=" + bin + ":" + os.Getenv("PATH"),
		"STUB_DIR=" + stub,
		"AUTO_MERGE_POLL_SECONDS=0",
	}, tc.env...)
	var out, errOut strings.Builder
	cmd.Stdout, cmd.Stderr = &out, &errOut
	code := 0
	if err := cmd.Run(); err != nil {
		var ee *exec.ExitError
		if !errors.As(err, &ee) {
			t.Fatalf("running %s: %v", script, err)
		}
		code = ee.ExitCode()
	}
	log, err := os.ReadFile(filepath.Join(stub, "gh.log"))
	if err != nil {
		t.Fatal(err)
	}
	return autoMergeRun{code: code, stdout: out.String(), stderr: errOut.String(),
		log: strings.Split(strings.TrimSpace(string(log)), "\n")}
}

func (r autoMergeRun) calls(prefix string) int {
	n := 0
	for _, l := range r.log {
		if strings.HasPrefix(l, prefix) {
			n++
		}
	}
	return n
}

const autoMergeRepo = "GITHUB_REPOSITORY=example/brigade"

var wantMerge = "gh pr merge 7 --repo example/brigade --squash --match-head-commit " + autoMergeSha

func TestAutoMergeMergesTheApprovedCommitOnlyOnceItsRequiredChecksPassed(t *testing.T) {
	t.Parallel()
	script := filepath.Join(testutil.RepoRoot(t), autoMergeScriptRel)
	askRuns := "gh api repos/example/brigade/commits/" + autoMergeSha + "/check-runs"
	for name, tc := range map[string]struct {
		c         autoMergeCase
		code      int
		merged    bool
		asked     int    // the times the approved commit's checks were read
		said      string // in stdout or stderr
		mergeLast bool   // the merge is the last call but for a read of the head after its refusal
	}{
		"green at once: merged at the approved commit": {
			c: autoMergeCase{heads: []string{autoMergeSha}, runs: [][]string{allGreen}}, merged: true, asked: 1,
			said: "the required checks (e2e fast lint server supabase) passed on " + autoMergeSha},
		"a required check still running is waited for": {
			c: autoMergeCase{heads: []string{autoMergeSha}, runs: [][]string{
				withRun(allGreen, "supabase", "in_progress null"), withRun(allGreen, "supabase", "queued null"), allGreen}},
			merged: true, asked: 3},
		"a required check with no run yet is waited for": {
			c:      autoMergeCase{heads: []string{autoMergeSha}, runs: [][]string{withRun(allGreen, "server", ""), allGreen}},
			merged: true, asked: 2},
		"a failed required check is never merged": {
			c:    autoMergeCase{heads: []string{autoMergeSha}, runs: [][]string{withRun(allGreen, "lint", "completed failure")}},
			code: 1, asked: 1, said: "the required check 'lint' did not pass on " + autoMergeSha},
		"a cancelled required check is never merged": {
			c:    autoMergeCase{heads: []string{autoMergeSha}, runs: [][]string{withRun(allGreen, "fast", "completed cancelled")}},
			code: 1, asked: 1, said: "'fast' did not pass"},
		"a failure while another check still runs is a failure": {
			c: autoMergeCase{heads: []string{autoMergeSha}, runs: [][]string{
				withRun(withRun(allGreen, "fast", "in_progress null"), "e2e", "completed timed_out")}},
			code: 1, asked: 1, said: "'e2e' did not pass"},
		"a head that moved after the approval is not merged, and not read for checks": {
			c:    autoMergeCase{heads: []string{autoMergeMoved}, runs: [][]string{allGreen}},
			said: "moved to " + autoMergeMoved + " after the approval of " + autoMergeSha + ": nothing is merged"},
		"a head that moves while the checks run is not merged": {
			c: autoMergeCase{heads: []string{autoMergeSha, autoMergeMoved}, runs: [][]string{
				withRun(allGreen, "e2e", "in_progress null"), allGreen}},
			asked: 1, said: "nothing is merged; the new head waits for its own review"},
		"a merge refused because the head moved at the last moment is no failure": {
			c:     autoMergeCase{heads: []string{autoMergeSha, autoMergeMoved}, runs: [][]string{allGreen}, merge: 1},
			asked: 1, said: "while it was merged at " + autoMergeSha, mergeLast: true},
		"a merge refused for another reason is a failure": {
			c:    autoMergeCase{heads: []string{autoMergeSha}, runs: [][]string{allGreen}, merge: 1},
			code: 1, asked: 1, said: "the merge of #7 at " + autoMergeSha + " was refused", mergeLast: true},
		"a base with no required check is never merged": {
			c:    autoMergeCase{rules: `[{"type":"deletion"}]`, heads: []string{autoMergeSha}, runs: [][]string{allGreen}},
			code: 1, said: "master has no required check"},
		"a check that never ends is given up on": {
			c: autoMergeCase{heads: []string{autoMergeSha}, runs: [][]string{withRun(allGreen, "server", "in_progress null")},
				env: []string{"AUTO_MERGE_WAIT_SECONDS=0"}},
			code: 1, asked: 1, said: "the required check 'server' had not ended on " + autoMergeSha},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			tc.c.env = append(tc.c.env, autoMergeRepo)
			r := runAutoMerge(t, script, tc.c, "7", autoMergeSha, "master")
			all := r.stdout + r.stderr
			if r.code != tc.code {
				t.Errorf("exit %d, want %d:\n%s\n%s", r.code, tc.code, all, strings.Join(r.log, "\n"))
			}
			if tc.said != "" && !strings.Contains(all, tc.said) {
				t.Errorf("the script did not say %q:\n%s", tc.said, all)
			}
			if got := r.calls(askRuns); got != tc.asked {
				t.Errorf("the approved commit's checks were read %d times, want %d:\n%s", got, tc.asked, strings.Join(r.log, "\n"))
			}
			if got := r.calls("gh api repos/example/brigade/commits/") - r.calls(askRuns); got != 0 {
				t.Errorf("the checks of a commit other than the approved one were read:\n%s", strings.Join(r.log, "\n"))
			}
			merges := r.calls("gh pr merge")
			wantMerges := 0
			if tc.merged || tc.mergeLast {
				wantMerges = 1
			}
			if merges != wantMerges {
				t.Fatalf("%d merges asked for, want %d:\n%s", merges, wantMerges, strings.Join(r.log, "\n"))
			}
			if merges == 1 && r.calls(wantMerge) != 1 {
				t.Errorf("the merge was not asked for as %q:\n%s", wantMerge, strings.Join(r.log, "\n"))
			}
		})
	}
}

func TestAutoMergeRefusesWhatItCannotCheck(t *testing.T) {
	t.Parallel()
	script := filepath.Join(testutil.RepoRoot(t), autoMergeScriptRel)
	c := autoMergeCase{heads: []string{autoMergeSha}, runs: [][]string{allGreen}}
	for name, tc := range map[string]struct {
		env  []string
		args []string
		want string
	}{
		"no number":         {[]string{autoMergeRepo}, []string{"", autoMergeSha, "master"}, "got the number ''"},
		"a short sha":       {[]string{autoMergeRepo}, []string{"7", autoMergeSha[:12], "master"}, "pass the full 40-character sha"},
		"no sha":            {[]string{autoMergeRepo}, []string{"7", "", "master"}, "got the sha ''"},
		"no branch":         {[]string{autoMergeRepo}, []string{"7", autoMergeSha}, "got the branch ''"},
		"a branch to quote": {[]string{autoMergeRepo}, []string{"7", autoMergeSha, "a b"}, "got the branch 'a b'"},
		"no repository":     {nil, []string{"7", autoMergeSha, "master"}, "GITHUB_REPOSITORY is not set"},
	} {
		c.env = tc.env
		r := runAutoMerge(t, script, c, tc.args...)
		if r.code != 1 || !strings.Contains(r.stderr, tc.want) {
			t.Errorf("%s: exit %d, want 1 and %q:\n%s%s", name, r.code, tc.want, r.stdout, r.stderr)
		}
		if len(r.log) != 1 || r.log[0] != "" {
			t.Errorf("%s: gh was asked before the arguments were read:\n%s", name, strings.Join(r.log, "\n"))
		}
	}
	c.env = []string{autoMergeRepo}
	c.rules = `[{"type":"required_status_checks","parameters":{"required_status_checks":[{"context":"fast $(x)"}]}}]`
	r := runAutoMerge(t, script, c, "7", autoMergeSha, "master")
	if r.code != 1 || !strings.Contains(r.stderr, "does not quote") || r.calls("gh pr merge") != 0 {
		t.Errorf("a required check's name the filter cannot hold was not refused: exit %d\n%s%s", r.code, r.stdout, r.stderr)
	}
}

// workflowRunLines is a workflow's lines that are not comments.
func workflowRunLines(t *testing.T, rel string) []string {
	t.Helper()
	b, err := os.ReadFile(filepath.Join(testutil.RepoRoot(t), rel))
	if err != nil {
		t.Fatal(err)
	}
	var out []string
	for _, l := range strings.Split(string(b), "\n") {
		if s := strings.TrimSpace(l); s != "" && !strings.HasPrefix(s, "#") {
			out = append(out, s)
		}
	}
	return out
}

func hasLine(lines []string, want string) bool {
	for _, l := range lines {
		if l == want {
			return true
		}
	}
	return false
}

// TestAutoMergeYmlArmsOnTheWholeLabelAndRunsTheDefaultBranchsScript: the label is one of the pull request's label
// names, compared whole (`contains` over a list is an element's equality; over the names joined into one string it
// was a search for the text, so `no-auto-merge` armed it); nothing arms GitHub's auto-merge; and the merge is the
// default branch's copy of the script, given the approved commit.
func TestAutoMergeYmlArmsOnTheWholeLabelAndRunsTheDefaultBranchsScript(t *testing.T) {
	t.Parallel()
	lines := workflowRunLines(t, ".github/workflows/auto-merge.yml")
	for _, want := range []string{
		"contains(github.event.pull_request.labels.*.name, 'auto-merge') &&",
		"github.event.review.commit_id == github.event.pull_request.head.sha",
		"APPROVED_SHA: ${{ github.event.review.commit_id }}",
		"DEFAULT_BRANCH: ${{ github.event.repository.default_branch }}",
		`gh api "repos/$GITHUB_REPOSITORY/contents/scripts/ci/auto-merge.sh?ref=$DEFAULT_BRANCH" \`,
		`sh "$RUNNER_TEMP/auto-merge.sh" "$PR" "$APPROVED_SHA" "$BASE"`,
	} {
		if !hasLine(lines, want) {
			t.Errorf("auto-merge.yml has no line %q", want)
		}
	}
	for _, l := range lines {
		for _, never := range []string{"join(", "--auto", "actions/checkout", "gh pr merge"} {
			if strings.Contains(l, never) {
				t.Errorf("auto-merge.yml has %q on the line %q", never, l)
			}
		}
	}
}

// TestTheReviewersGuardRunsTheBasesCopy: the reviewer's job checks out the pull request's tree and holds the
// identity the action exchanges for the Claude App's token, so its guard is the base's copy of pr-guard.sh,
// and nothing in it runs the checkout's.
func TestTheReviewersGuardRunsTheBasesCopy(t *testing.T) {
	t.Parallel()
	lines := workflowRunLines(t, ".github/workflows/review-pull-request.yml")
	for _, want := range []string{
		`git show "$BASE_SHA:scripts/ci/pr-guard.sh" > "$RUNNER_TEMP/pr-guard.sh"`,
		`sh "$RUNNER_TEMP/pr-guard.sh" "$BASE_SHA" "$HEAD_SHA" 2>&1 | tee "$RUNNER_TEMP/pr-guard.log"`,
	} {
		if !hasLine(lines, want) {
			t.Errorf("review-pull-request.yml has no line %q", want)
		}
	}
	for _, l := range lines {
		if strings.Contains(l, "scripts/ci/") && !strings.Contains(l, `"$BASE_SHA:scripts/ci/`) && !strings.HasPrefix(l, "echo ") {
			t.Errorf("review-pull-request.yml runs or reads a script of the checkout: %q", l)
		}
	}
}
