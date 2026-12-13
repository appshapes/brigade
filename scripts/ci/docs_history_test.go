//go:build !windows

// docs_decisions_test.go runs in docs-history.yml and not in ci.yml's `fast` job (work item 556, ADR 0044). The
// three are held together here, in a test `fast` runs: the workflow's `-run` pattern names every test of that
// file and no other test of this package, so a test added to the file is not left out of every run in CI; each of
// the file's tests skips first under the variable; and `fast` is the one job that sets it, so an agent's gate,
// which runs `make test`, still runs the file.
package ci_test

import (
	"go/ast"
	"go/parser"
	"go/token"
	"path/filepath"
	"regexp"
	"slices"
	"strings"
	"testing"

	"github.com/appshapes/brigade/internal/testutil"
)

const (
	docsHistoryWorkflow = ".github/workflows/docs-history.yml"
	docsHistoryFile     = "docs_decisions_test.go"
)

// testFuncs returns the top-level tests a test file of this package declares, each with whether its first
// statement is a call of historyElsewhere.
func testFuncs(t *testing.T, path string) map[string]bool {
	t.Helper()
	f, err := parser.ParseFile(token.NewFileSet(), path, nil, parser.SkipObjectResolution)
	if err != nil {
		t.Fatal(err)
	}
	out := map[string]bool{}
	for _, d := range f.Decls {
		fn, ok := d.(*ast.FuncDecl)
		if !ok || fn.Recv != nil || !strings.HasPrefix(fn.Name.Name, "Test") || fn.Body == nil {
			continue
		}
		out[fn.Name.Name] = firstCalls(fn.Body, "historyElsewhere")
	}
	return out
}

// firstCalls says whether a body's first statement is a call of the named function.
func firstCalls(body *ast.BlockStmt, name string) bool {
	if len(body.List) == 0 {
		return false
	}
	stmt, ok := body.List[0].(*ast.ExprStmt)
	if !ok {
		return false
	}
	call, ok := stmt.X.(*ast.CallExpr)
	if !ok {
		return false
	}
	id, ok := call.Fun.(*ast.Ident)
	return ok && id.Name == name
}

func TestDocsHistoryRunsWhatFastSkips(t *testing.T) {
	t.Parallel()
	dir := filepath.Join(testutil.RepoRoot(t), "scripts", "ci")

	own := testFuncs(t, filepath.Join(dir, docsHistoryFile))
	if len(own) == 0 {
		t.Fatalf("%s declares no test", docsHistoryFile)
	}
	for name, skips := range own {
		if !skips {
			t.Errorf("%s: %s does not call historyElsewhere first, so `fast` runs it", docsHistoryFile, name)
		}
	}

	workflow := readRepoFile(t, docsHistoryWorkflow)
	m := regexp.MustCompile(`go test [^\n]*-run '([^']+)'[^\n]*\./scripts/ci/`).FindStringSubmatch(workflow)
	if m == nil {
		t.Fatalf("%s: no `go test … -run '<pattern>' … ./scripts/ci/` step", docsHistoryWorkflow)
	}
	run, err := regexp.Compile(m[1])
	if err != nil {
		t.Fatalf("%s: the -run pattern %q: %v", docsHistoryWorkflow, m[1], err)
	}
	for name := range own {
		if !run.MatchString(name) {
			t.Errorf("%s: its -run pattern leaves out %s of %s, which `fast` skips: no run in CI has it", docsHistoryWorkflow, name, docsHistoryFile)
		}
	}
	files, err := filepath.Glob(filepath.Join(dir, "*_test.go"))
	if err != nil {
		t.Fatal(err)
	}
	for _, path := range files {
		if filepath.Base(path) == docsHistoryFile {
			continue
		}
		for name := range testFuncs(t, path) {
			if run.MatchString(name) {
				t.Errorf("%s: its -run pattern takes in %s of %s, which is not the file's", docsHistoryWorkflow, name, filepath.Base(path))
			}
		}
	}
	for _, want := range []string{"schedule:", "workflow_dispatch:", "'internal/docscheck/**'", "'internal/adapterkit/**'",
		"'scripts/ci/" + docsHistoryFile + "'", "'" + docsHistoryWorkflow + "'"} {
		if !strings.Contains(workflow, want) {
			t.Errorf("%s: no %s", docsHistoryWorkflow, want)
		}
	}

	// `fast`'s `make build test` step sets the variable, and nothing else that runs `make test` does: no other
	// line of ci.yml, no other workflow, no script and no agent's brief.
	ci := readRepoFile(t, ".github/workflows/ci.yml")
	step := yamlBlock(yamlBlock(ci, "  fast:"), "      - run: make build test ")
	if !regexp.MustCompile(regexp.QuoteMeta(docsHistoryElsewhereVar) + `: "?1"?\b`).MatchString(step) {
		t.Errorf("ci.yml: the `fast` job's `make build test` step does not set %s to 1", docsHistoryElsewhereVar)
	}
	var setting []string
	for line := range strings.Lines(ci) {
		if strings.Contains(line, docsHistoryElsewhereVar) && !strings.HasPrefix(strings.TrimSpace(line), "#") {
			setting = append(setting, strings.TrimSpace(line))
		}
	}
	if len(setting) != 1 {
		t.Errorf("ci.yml names %s on %d lines that are no comment, want 1, in `fast`'s test step: %q", docsHistoryElsewhereVar, len(setting), setting)
	}
	root := testutil.RepoRoot(t)
	others := []string{"Makefile"}
	for _, pattern := range []string{".github/workflows/*.yml", "scripts/ci/*.sh", "scripts/*.sh", ".claude/agents/*.md"} {
		paths, err := filepath.Glob(filepath.Join(root, filepath.FromSlash(pattern)))
		if err != nil {
			t.Fatal(err)
		}
		for _, path := range paths {
			rel, err := filepath.Rel(root, path)
			if err != nil {
				t.Fatal(err)
			}
			if rel = filepath.ToSlash(rel); !slices.Contains([]string{".github/workflows/ci.yml", docsHistoryWorkflow}, rel) {
				others = append(others, rel)
			}
		}
	}
	for _, rel := range others {
		if strings.Contains(readRepoFile(t, rel), docsHistoryElsewhereVar) {
			t.Errorf("%s names %s: only `fast` leaves the file to docs-history.yml", rel, docsHistoryElsewhereVar)
		}
	}
}

// yamlBlock returns the block of a YAML text that begins at the line starting with head and runs to the next line
// at the same indentation or less, or "" when no line starts with head. The indentation is head's leading spaces.
func yamlBlock(text, head string) string {
	indent := len(head) - len(strings.TrimLeft(head, " "))
	var b strings.Builder
	in := false
	for line := range strings.Lines(text) {
		if !in {
			if strings.HasPrefix(line, head) {
				in = true
				b.WriteString(line)
			}
			continue
		}
		if trimmed := strings.TrimLeft(line, " "); trimmed != "\n" && trimmed != "" && len(line)-len(trimmed) <= indent &&
			!strings.HasPrefix(trimmed, "#") {
			break
		}
		b.WriteString(line)
	}
	return b.String()
}
