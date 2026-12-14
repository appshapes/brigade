//go:build !windows

// The manifest gate. The plugin check (internal/packagecheck) is textual by design, as the shell script it replaced was, and
// `claude plugin validate` never runs in CI, because CI has no `claude` binary — so nothing else parses
// plugin/.claude-plugin/plugin.json, plugin/hooks/hooks.json and .claude-plugin/marketplace.json as JSON and
// asserts what is IN them. This file does, against the real committed tree, and then proves each assertion can
// fail by re-running it against a mutated copy under t.TempDir().
package ci_test

import (
	"encoding/json"
	"fmt"
	"io/fs"
	"maps"
	"os"
	"path/filepath"
	"regexp"
	"slices"
	"strings"
	"testing"

	"github.com/appshapes/brigade/internal/testutil"
)

// The four files under test, relative to the repository root.
const (
	pluginManifestRel = "plugin/.claude-plugin/plugin.json"
	hooksManifestRel  = "plugin/hooks/hooks.json"
	marketplaceRel    = ".claude-plugin/marketplace.json"
	versionPinRel     = "plugin/bin/VERSION"
	skillsDirRel      = "plugin/skills"
	pluginDirRel      = "plugin"
)

// versionLine is the Go spelling of the anchored sed the three shell readers use to pull the manifest's
// version — the plugin check, scripts/ci/checksums-check.sh and .github/workflows/release.yml all
// run `sed -nE 's/^[[:space:]]*"version":[[:space:]]*"([^"]+)".*/\1/p'`, and scripts/release-prep.sh REWRITES
// that line in place. A minified manifest reads as "declares no version" to all four, so the on-its-own-line
// rule is a real constraint and this pattern is what enforces it here.
var versionLine = regexp.MustCompile(`(?m)^[[:blank:]]*"version":[[:blank:]]*"([^"]+)"`)

// hookEvents maps each lifecycle event to the second word of its `args` array (plan 6.3).
var hookEvents = map[string]string{
	"SessionEnd":       "session-end",
	"SessionStart":     "session-start",
	"UserPromptSubmit": "prompt",
}

// skillFrontmatterKeys is the frontmatter surface Claude Code 2.1.259 recognises in a SKILL.md (brief section 3,
// docs re-read 2026-09-03). `claude plugin validate --strict` rejects an unrecognised top-level field in
// plugin.json but NOT in a skill's frontmatter -- measured: a `not-a-real-field: nonsense` line in
// plugin/skills/setup/SKILL.md leaves the strict JSON report `"success": true, "contents": []`. So a typo
// (`allowed_tools`, `userInvocable`, `when-to-use`) would be silently ignored at load time, and the grant or the
// intent it was meant to express would simply not exist. Nothing else in the repository would notice; this does.
var skillFrontmatterKeys = []string{
	"agent", "allowed-tools", "argument-hint", "arguments", "background", "compatibility", "context",
	"description", "disable-model-invocation", "disallowed-tools", "effort", "hooks", "license", "metadata",
	"model", "name", "paths", "shell", "user-invocable", "when_to_use",
}

// topLevelFrontmatterKey matches a frontmatter line that opens a top-level key. Continuation lines of a folded
// block (`description: >-`) are indented, so they never match.
var topLevelFrontmatterKey = regexp.MustCompile(`^([A-Za-z0-9_.-]+):`)

// ---------------------------------------------------------------------------------------------------------
// reporting
//
// Every assertion below is written against `reporter` rather than *testing.T so that the SAME code can run
// twice: once against the repository, where a failure is a failure, and once against a deliberately mutated
// copy, where a failure is the expected result and silence is the bug.

type reporter interface {
	Helper()
	Errorf(format string, args ...any)
}

// recorder is the reporter used against a mutated copy: it collects what would have been reported.
type recorder struct{ msgs []string }

func (*recorder) Helper() {}

func (r *recorder) Errorf(format string, args ...any) {
	r.msgs = append(r.msgs, fmt.Sprintf(format, args...))
}

// ---------------------------------------------------------------------------------------------------------
// reading

func readText(r reporter, root, rel string) (string, bool) {
	r.Helper()
	data, err := os.ReadFile(filepath.Join(root, rel))
	if err != nil {
		r.Errorf("reading %s: %v", rel, err)
		return "", false
	}
	return string(data), true
}

func readJSONObject(r reporter, root, rel string) (map[string]any, bool) {
	r.Helper()
	text, ok := readText(r, root, rel)
	if !ok {
		return nil, false
	}
	var m map[string]any
	if err := json.Unmarshal([]byte(text), &m); err != nil {
		r.Errorf("%s is not a JSON object: %v", rel, err)
		return nil, false
	}
	return m, true
}

func stringField(r reporter, rel string, m map[string]any, key string) (string, bool) {
	r.Helper()
	v, present := m[key]
	if !present {
		r.Errorf("%s declares no %q", rel, key)
		return "", false
	}
	s, ok := v.(string)
	if !ok {
		r.Errorf("%s: %q is %T, want a string", rel, key, v)
		return "", false
	}
	return s, true
}

// ---------------------------------------------------------------------------------------------------------
// (a) all three manifests are valid JSON

func checkJSONWellFormed(r reporter, root string) {
	r.Helper()
	for _, rel := range []string{pluginManifestRel, hooksManifestRel, marketplaceRel} {
		readJSONObject(r, root, rel)
	}
}

// ---------------------------------------------------------------------------------------------------------
// (b) the plugin's identity and its version pin

func checkPluginIdentity(r reporter, root string) {
	r.Helper()
	m, ok := readJSONObject(r, root, pluginManifestRel)
	if !ok {
		return
	}
	if name, ok := stringField(r, pluginManifestRel, m, "name"); ok && name != "brigade" {
		r.Errorf("%s: name is %q, want %q", pluginManifestRel, name, "brigade")
	}

	pin, ok := readText(r, root, versionPinRel)
	if !ok {
		return
	}
	pin = strings.TrimRight(pin, "\n")
	if pin == "" || strings.Contains(pin, "\n") {
		r.Errorf("%s must be exactly one non-empty line, got %q", versionPinRel, pin)
		return
	}
	manifestVersion, ok := stringField(r, pluginManifestRel, m, "version")
	if !ok {
		return
	}
	if manifestVersion != pin {
		r.Errorf("%s version %q != %s %q", pluginManifestRel, manifestVersion, versionPinRel, pin)
	}

	// The on-its-own-line rule: what the three shell readers see must be the manifest's own version, and it
	// must be the FIRST match so a nested "version" could never be read instead.
	text, ok := readText(r, root, pluginManifestRel)
	if !ok {
		return
	}
	match := versionLine.FindStringSubmatch(text)
	if match == nil {
		r.Errorf("%s has no line matching %s: the shell readers would report \"declares no version\"",
			pluginManifestRel, versionLine)
		return
	}
	if match[1] != manifestVersion {
		r.Errorf("%s: the first anchored \"version\" line reads %q but the parsed manifest version is %q",
			pluginManifestRel, match[1], manifestVersion)
	}
}

// ---------------------------------------------------------------------------------------------------------
// (c) keys the manifest must NOT carry

func checkPluginForbiddenKeys(r reporter, root string) {
	r.Helper()
	m, ok := readJSONObject(r, root, pluginManifestRel)
	if !ok {
		return
	}
	// mcpServers and channels: D34 (the plugin is a CLI, never an MCP server — the owner's own decision), and
	// the plugin check's check 4 fails on either anywhere under plugin/. Nothing else is forbidden: what
	// the manifest may otherwise declare is the plugin's to decide (open by default, Rjae's ruling 2026-09-08).
	for _, key := range []string{"mcpServers", "channels"} {
		if _, present := m[key]; present {
			r.Errorf("%s must not declare %q", pluginManifestRel, key)
		}
	}
}

// ---------------------------------------------------------------------------------------------------------
// (d) userConfig: every option is an object with a non-empty title and description, and a default of its
// declared type. Which options exist, which fields they carry (an enum, say) and which types they use are the
// plugin's to decide (open by default, Rjae's ruling 2026-09-08); the hook validates values at runtime (P3-4).

func checkUserConfig(r reporter, root string) {
	r.Helper()
	m, ok := readJSONObject(r, root, pluginManifestRel)
	if !ok {
		return
	}
	raw, present := m["userConfig"]
	if !present {
		r.Errorf("%s declares no userConfig", pluginManifestRel)
		return
	}
	uc, ok := raw.(map[string]any)
	if !ok {
		r.Errorf("%s: userConfig is %T, want an object", pluginManifestRel, raw)
		return
	}
	for _, name := range slices.Sorted(maps.Keys(uc)) {
		opt, ok := uc[name].(map[string]any)
		if !ok {
			r.Errorf("%s: userConfig.%s is %T, want an object", pluginManifestRel, name, uc[name])
			continue
		}
		for _, field := range []string{"title", "description"} {
			if s, ok := opt[field].(string); !ok || s == "" {
				r.Errorf("%s: userConfig.%s.%s is %#v, want a non-empty string", pluginManifestRel, name, field, opt[field])
			}
		}
		typ, _ := opt["type"].(string)
		switch typ {
		case "string":
			if _, ok := opt["default"].(string); !ok {
				r.Errorf("%s: userConfig.%s is type string but its default is %#v", pluginManifestRel, name, opt["default"])
			}
		case "boolean":
			if _, ok := opt["default"].(bool); !ok {
				r.Errorf("%s: userConfig.%s is type boolean but its default is %#v", pluginManifestRel, name, opt["default"])
			}
		}
	}
}

// ---------------------------------------------------------------------------------------------------------
// (e) hooks.json: the three Brigade hooks are wired, in exec form, with no matcher. A further event, group or
// hook beside them is the plugin's to add (open by default, Rjae's ruling 2026-09-08); the checks below look
// for the bootstrap hook of each lifecycle event and leave anything else alone.

// firstGroup returns the single group object of one event, or nil when the shape is not one group.
func firstGroup(hooks map[string]any, event string) map[string]any {
	groups, ok := hooks[event].([]any)
	if !ok || len(groups) != 1 {
		return nil
	}
	group, _ := groups[0].(map[string]any)
	return group
}

// firstHook returns the single hook object of one event, or nil when the shape is not one hook in one group.
func firstHook(hooks map[string]any, event string) map[string]any {
	group := firstGroup(hooks, event)
	if group == nil {
		return nil
	}
	inner, ok := group["hooks"].([]any)
	if !ok || len(inner) != 1 {
		return nil
	}
	hook, _ := inner[0].(map[string]any)
	return hook
}

func checkHooks(r reporter, root string) {
	r.Helper()
	m, ok := readJSONObject(r, root, hooksManifestRel)
	if !ok {
		return
	}
	hooks, ok := m["hooks"].(map[string]any)
	if !ok {
		r.Errorf("%s: hooks is %T, want an object", hooksManifestRel, m["hooks"])
		return
	}
	const bootstrap = "${CLAUDE_PLUGIN_ROOT}/bin/brigade"
	for _, event := range slices.Sorted(maps.Keys(hookEvents)) {
		groups, ok := hooks[event].([]any)
		if !ok || len(groups) == 0 {
			r.Errorf("%s: %s is not wired; all three lifecycle events must reach the bootstrap", hooksManifestRel, event)
			continue
		}
		found := false
		for _, g := range groups {
			group, _ := g.(map[string]any)
			if group == nil {
				continue
			}
			// No matcher: every SessionStart source goes through the hook (compact is a no-op inside it)
			// and every SessionEnd reason does too.
			if _, present := group["matcher"]; present {
				r.Errorf("%s: %s declares a matcher; all sources and reasons must reach the hook", hooksManifestRel, event)
			}
			inner, _ := group["hooks"].([]any)
			for _, h := range inner {
				hook, _ := h.(map[string]any)
				if hook == nil {
					continue
				}
				// The bootstrap's own hook is the one held to the shape; the command must be the full path
				// because hooks have no bin/ on their PATH and a bare name could resolve to a shadowing binary.
				if cmd, _ := hook["command"].(string); cmd != bootstrap {
					continue
				}
				found = true
				if _, present := hook["matcher"]; present {
					r.Errorf("%s: the %s hook declares a matcher", hooksManifestRel, event)
				}
				if typ, _ := hook["type"].(string); typ != "command" {
					r.Errorf("%s: the %s hook type is %#v, want \"command\"", hooksManifestRel, event, hook["type"])
				}
				wantArgs := []any{"hook", hookEvents[event]}
				if args, _ := hook["args"].([]any); !slices.Equal(args, wantArgs) {
					r.Errorf("%s: the %s hook args are %#v, want %#v", hooksManifestRel, event, hook["args"], wantArgs)
				}
				if timeout, ok := hook["timeout"].(float64); !ok || timeout <= 0 {
					r.Errorf("%s: the %s hook timeout is %#v, want a positive number of seconds",
						hooksManifestRel, event, hook["timeout"])
				}
			}
		}
		if !found {
			r.Errorf("%s: %s has no hook running %q with args [hook %s]", hooksManifestRel, event, bootstrap, hookEvents[event])
		}
	}
}

// ---------------------------------------------------------------------------------------------------------
// (f) the marketplace entry

func checkMarketplace(r reporter, root string) {
	r.Helper()
	m, ok := readJSONObject(r, root, marketplaceRel)
	if !ok {
		return
	}
	plugins, ok := m["plugins"].([]any)
	if !ok || len(plugins) == 0 {
		r.Errorf("%s: plugins is %#v, want an array with the brigade entry", marketplaceRel, m["plugins"])
		return
	}
	// The brigade entry must point at the tree plugin-check verifies; what else the marketplace lists is its
	// own business (open by default, Rjae's ruling 2026-09-08).
	var entry map[string]any
	for _, p := range plugins {
		if e, ok := p.(map[string]any); ok && e["name"] == "brigade" {
			entry = e
		}
	}
	if entry == nil {
		r.Errorf("%s: no plugins entry named %q", marketplaceRel, "brigade")
		return
	}
	// The source is the plugin's directory at a release's commit (work item 543): the form and the commit are
	// the pin's to hold (internal/packagecheck/pin.go, make plugin-check); here only that the entry names the
	// tree plugin-check verifies.
	if source, ok := entry["source"].(map[string]any); !ok || source["path"] != "plugin" {
		r.Errorf("%s: the brigade entry's source is %#v, want the pinned form naming the path %q", marketplaceRel, entry["source"], "plugin")
	}
	// No version on the entry: the validator checks it against plugin.json, and `make release` bumps only
	// plugin.json and plugin/bin/VERSION, so a marketplace version would drift on the first release.
	if _, present := entry["version"]; present {
		r.Errorf("%s: the brigade entry must not carry a version; `make release` bumps only %s and %s",
			marketplaceRel, pluginManifestRel, versionPinRel)
	}
}

// ---------------------------------------------------------------------------------------------------------
// (g) the skills

// frontmatter returns the lines between the opening and closing `---` of a SKILL.md. Claude Code reads the
// frontmatter only when `---` is line 1, so that is asserted rather than tolerated.
func frontmatter(r reporter, root, rel string) ([]string, bool) {
	r.Helper()
	text, ok := readText(r, root, rel)
	if !ok {
		return nil, false
	}
	lines := strings.Split(text, "\n")
	if len(lines) == 0 || lines[0] != "---" {
		r.Errorf("%s: line 1 must be exactly \"---\" or the frontmatter is not read", rel)
		return nil, false
	}
	for i := 1; i < len(lines); i++ {
		if lines[i] == "---" {
			return lines[1:i], true
		}
	}
	r.Errorf("%s: the frontmatter is never closed with \"---\"", rel)
	return nil, false
}

// frontmatterValue returns the value of a top-level frontmatter key, and whether the key is present.
func frontmatterValue(lines []string, key string) (string, bool) {
	for _, line := range lines {
		if rest, found := strings.CutPrefix(line, key+":"); found {
			return strings.TrimSpace(rest), true
		}
	}
	return "", false
}

// frontmatterFolded returns a `key: >-` block's text as YAML folds it: the indented continuation lines
// joined by single spaces, so a sentence that wraps across lines in the file can still be pinned byte for
// byte against the text Claude Code reads. It handles ONLY the folded form: whatever follows `key:` on the
// key's own line is dropped (the `>-` indicator), so a skill that wrote a one-line `description: ...` would
// fold to "" here and fail the pin rather than pass it by accident.
func frontmatterFolded(lines []string, key string) (string, bool) {
	var parts []string
	in := false
	for _, line := range lines {
		if in {
			if !strings.HasPrefix(line, " ") {
				break
			}
			parts = append(parts, strings.TrimSpace(line))
			continue
		}
		if _, found := strings.CutPrefix(line, key+":"); found {
			in = true
		}
	}
	return strings.Join(parts, " "), in
}

// doingSentence is the one card-25 text present in every permission mode and every subagent -- the
// team-messaging skill's frontmatter is loaded whatever the hook prints -- so it is conditional on purpose
// (an unconditional "publish your doing line" here would be a second, ungated trigger) and pinned byte for
// byte (plan .context/plans/session-doing.md, row P16-5).
const doingSentence = "Also use it when a `Brigade doing:` line asks this session to say what it is working on; subagents never do."

func checkSkills(r reporter, root string) {
	r.Helper()
	entries, err := os.ReadDir(filepath.Join(root, skillsDirRel))
	if err != nil {
		r.Errorf("reading %s: %v", skillsDirRel, err)
		return
	}
	var found []string
	for _, e := range entries {
		if !e.IsDir() {
			r.Errorf("%s/%s is not a directory; skills are %s/<name>/SKILL.md", skillsDirRel, e.Name(), skillsDirRel)
			continue
		}
		found = append(found, e.Name())
	}
	slices.Sort(found)
	for _, name := range found {
		rel := filepath.Join(skillsDirRel, name, "SKILL.md")
		lines, ok := frontmatter(r, root, rel)
		if !ok {
			continue
		}
		// `name` is optional (Claude Code defaults it to the directory); when present it is the command name
		// after the colon, so it must be the directory name or the docs' /brigade:<name> goes nowhere.
		if got, present := frontmatterValue(lines, "name"); present && got != name {
			r.Errorf("%s: frontmatter name is %q, want the directory name %q", rel, got, name)
		}
		if _, present := frontmatterValue(lines, "description"); !present {
			r.Errorf("%s: frontmatter declares no description; the listing shows nothing", rel)
		}
		for _, line := range lines {
			m := topLevelFrontmatterKey.FindStringSubmatch(line)
			if m == nil || slices.Contains(skillFrontmatterKeys, m[1]) {
				continue
			}
			r.Errorf("%s: frontmatter declares %q, which Claude Code does not recognise; it is read as nothing",
				rel, m[1])
		}
		// The team-messaging declaration is what buys the model an unprompted `brigade` call for the turn
		// that invoked the skill (D20), and only a pattern that MATCHES buys the Bash silence (E0-8) — so
		// its exact text is pinned. Every other skill declares what it needs, or nothing (open by default,
		// Rjae's ruling 2026-09-08; the earlier "only team-messaging may declare allowed-tools" and the exact
		// two-skill set were policy the owner never approved and are gone).
		if name == "team-messaging" {
			if got, present := frontmatterValue(lines, "allowed-tools"); !present || got != "Bash(brigade:*)" {
				r.Errorf("%s: allowed-tools is %q (present=%v), want %q", rel, got, present, "Bash(brigade:*)")
			}
			if folded, _ := frontmatterFolded(lines, "description"); !strings.Contains(folded, doingSentence) {
				r.Errorf("%s: the description no longer carries the doing sentence byte for byte: %q", rel, doingSentence)
			}
		}
	}
}

// ---------------------------------------------------------------------------------------------------------
// the check table, and the run against the real tree

type manifestCheck struct {
	name string
	fn   func(r reporter, root string)
}

var manifestChecks = []manifestCheck{
	{"a_valid_json", checkJSONWellFormed},
	{"b_name_and_version_pin", checkPluginIdentity},
	{"c_no_forbidden_manifest_keys", checkPluginForbiddenKeys},
	{"d_user_config", checkUserConfig},
	{"e_hooks", checkHooks},
	{"f_marketplace", checkMarketplace},
	{"g_skills", checkSkills},
}

// checkManifests runs every manifest assertion against the plugin tree rooted at root, one subtest each.
func checkManifests(t *testing.T, root string) {
	t.Helper()
	for _, c := range manifestChecks {
		t.Run(c.name, func(t *testing.T) { c.fn(t, root) })
	}
}

func TestManifests(t *testing.T) {
	checkManifests(t, testutil.RepoRoot(t))
}

// ---------------------------------------------------------------------------------------------------------
// mutations: every assertion above, shown failing
//
// A check that has never been seen to fail is not a check. Each case below copies the four real files into
// t.TempDir(), makes ONE change, and requires the matching check to report at least once.

// copyManifestTree copies plugin/ and .claude-plugin/marketplace.json into a fresh temporary root.
func copyManifestTree(t *testing.T) string {
	t.Helper()
	src := testutil.RepoRoot(t)
	dst := t.TempDir()
	for _, rel := range []string{pluginDirRel, filepath.Dir(marketplaceRel)} {
		from := filepath.Join(src, rel)
		err := filepath.WalkDir(from, func(path string, d fs.DirEntry, err error) error {
			if err != nil {
				return err
			}
			r, err := filepath.Rel(src, path)
			if err != nil {
				return err
			}
			target := filepath.Join(dst, r)
			if d.IsDir() {
				return os.MkdirAll(target, 0o700)
			}
			//nolint:gosec // G122: same walk, same reason -- the source is the repository's own tree.
			data, err := os.ReadFile(path)
			if err != nil {
				return err
			}
			//nolint:gosec // G703: target is filepath.Join(t.TempDir(), <path relative to the repository root>).
			return os.WriteFile(target, data, 0o600)
		})
		if err != nil {
			t.Fatalf("copying %s: %v", rel, err)
		}
	}
	return dst
}

// editJSON rewrites one manifest of the copy. indent keeps one key per line, which is what the anchored
// "version" readers depend on; compact is used by the mutation that deliberately minifies the manifest.
func editJSON(t *testing.T, path string, indent bool, edit func(m map[string]any)) {
	t.Helper()
	data, err := os.ReadFile(path)
	if err != nil {
		t.Fatalf("reading %s: %v", path, err)
	}
	var m map[string]any
	if err := json.Unmarshal(data, &m); err != nil {
		t.Fatalf("parsing %s: %v", path, err)
	}
	edit(m)
	var out []byte
	if indent {
		out, err = json.MarshalIndent(m, "", "  ")
	} else {
		out, err = json.Marshal(m)
	}
	if err != nil {
		t.Fatalf("re-encoding %s: %v", path, err)
	}
	if err := os.WriteFile(path, append(out, '\n'), 0o600); err != nil {
		t.Fatalf("writing %s: %v", path, err)
	}
}

type mutation func(t *testing.T, root string)

func editManifest(rel string, indent bool, edit func(m map[string]any)) mutation {
	return func(t *testing.T, root string) {
		t.Helper()
		editJSON(t, filepath.Join(root, rel), indent, edit)
	}
}

func editHookMap(edit func(hooks map[string]any)) mutation {
	return func(t *testing.T, root string) {
		t.Helper()
		editJSON(t, filepath.Join(root, hooksManifestRel), true, func(m map[string]any) {
			hooks, ok := m["hooks"].(map[string]any)
			if !ok {
				t.Fatalf("%s: hooks is not an object; the copy is wrong, not the mutation", hooksManifestRel)
			}
			edit(hooks)
		})
	}
}

func editUserConfig(edit func(uc map[string]any)) mutation {
	return editManifest(pluginManifestRel, true, func(m map[string]any) {
		if uc, ok := m["userConfig"].(map[string]any); ok {
			edit(uc)
		}
	})
}

func truncateJSON(rel string) mutation {
	return func(t *testing.T, root string) {
		t.Helper()
		path := filepath.Join(root, rel)
		data, err := os.ReadFile(path)
		if err != nil {
			t.Fatalf("reading %s: %v", path, err)
		}
		//nolint:gosec // G703: path is filepath.Join(t.TempDir(), <constant from the table below>).
		if err := os.WriteFile(path, append(data, '{'), 0o600); err != nil {
			t.Fatalf("writing %s: %v", path, err)
		}
	}
}

func appendToFile(rel, text string) mutation {
	return func(t *testing.T, root string) {
		t.Helper()
		path := filepath.Join(root, rel)
		data, err := os.ReadFile(path)
		if err != nil {
			t.Fatalf("reading %s: %v", path, err)
		}
		//nolint:gosec // G703: path is filepath.Join(t.TempDir(), <constant from the table below>).
		if err := os.WriteFile(path, append(data, text...), 0o600); err != nil {
			t.Fatalf("writing %s: %v", path, err)
		}
	}
}

// writeFile replaces a file wholesale.
func writeFile(rel, text string) mutation {
	return func(t *testing.T, root string) {
		t.Helper()
		//nolint:gosec // G703: path is filepath.Join(t.TempDir(), <constant from the table below>).
		if err := os.WriteFile(filepath.Join(root, rel), []byte(text), 0o600); err != nil {
			t.Fatalf("writing %s: %v", rel, err)
		}
	}
}

// replaceInFile swaps one exact substring, failing loudly when the anchor is gone so a mutation can never
// silently apply to nothing.
func replaceInFile(rel, old, replacement string) mutation {
	return func(t *testing.T, root string) {
		t.Helper()
		path := filepath.Join(root, rel)
		//nolint:gosec // G304: path is filepath.Join(t.TempDir(), <constant from the table below>).
		data, err := os.ReadFile(path)
		if err != nil {
			t.Fatalf("reading %s: %v", path, err)
		}
		if !strings.Contains(string(data), old) {
			t.Fatalf("%s no longer contains the anchor %q, so this mutation would be vacuous", rel, old)
		}
		//nolint:gosec // G703: as above.
		if err := os.WriteFile(path, []byte(strings.Replace(string(data), old, replacement, 1)), 0o600); err != nil {
			t.Fatalf("writing %s: %v", path, err)
		}
	}
}

// insertFrontmatterLine adds one frontmatter line immediately after an existing one, failing loudly when the
// anchor line is gone (a mutation that silently applies to nothing would make its subtest vacuous).
func insertFrontmatterLine(rel, after, line string) mutation {
	return func(t *testing.T, root string) {
		t.Helper()
		path := filepath.Join(root, rel)
		data, err := os.ReadFile(path)
		if err != nil {
			t.Fatalf("reading %s: %v", path, err)
		}
		out := strings.Replace(string(data), after+"\n", after+"\n"+line+"\n", 1)
		if out == string(data) {
			t.Fatalf("%s: no %q line to anchor the mutation to", path, after)
		}
		//nolint:gosec // G703: path is filepath.Join(t.TempDir(), <constant from the table below>).
		if err := os.WriteFile(path, []byte(out), 0o600); err != nil {
			t.Fatalf("writing %s: %v", path, err)
		}
	}
}

func dropFrontmatterLine(rel, key string) mutation {
	return func(t *testing.T, root string) {
		t.Helper()
		path := filepath.Join(root, rel)
		data, err := os.ReadFile(path)
		if err != nil {
			t.Fatalf("reading %s: %v", path, err)
		}
		var kept []string
		for _, line := range strings.Split(string(data), "\n") {
			if strings.HasPrefix(line, key+":") {
				continue
			}
			kept = append(kept, line)
		}
		//nolint:gosec // G703: path is filepath.Join(t.TempDir(), <constant from the table below>).
		if err := os.WriteFile(path, []byte(strings.Join(kept, "\n")), 0o600); err != nil {
			t.Fatalf("writing %s: %v", path, err)
		}
	}
}

var manifestMutations = []struct {
	name    string
	check   func(r reporter, root string)
	mutate  mutation
	because string
}{
	{
		"a_plugin_json_is_not_json", checkJSONWellFormed, truncateJSON(pluginManifestRel),
		"a manifest that does not parse must not read as green",
	},
	{
		"a_hooks_json_is_not_json", checkJSONWellFormed, truncateJSON(hooksManifestRel),
		"same for the hooks manifest",
	},
	{
		"a_marketplace_json_is_not_json", checkJSONWellFormed, truncateJSON(marketplaceRel),
		"same for the marketplace manifest",
	},
	{
		"b_plugin_is_renamed", checkPluginIdentity,
		editManifest(pluginManifestRel, true, func(m map[string]any) { m["name"] = "brigade-next" }),
		"the plugin's name is the pluginConfigs key and the skill prefix",
	},
	{
		"b_version_drifts_from_the_pin", checkPluginIdentity,
		editManifest(pluginManifestRel, true, func(m map[string]any) { m["version"] = "9.9.9" }),
		"plugin.json and plugin/bin/VERSION must name the same release",
	},
	{
		"b_manifest_is_minified", checkPluginIdentity,
		editManifest(pluginManifestRel, false, func(map[string]any) {}),
		"a one-line manifest reads as \"declares no version\" to plugin-check, checksums-check and release.yml",
	},
	{
		"c_mcp_server_appears", checkPluginForbiddenKeys,
		editManifest(pluginManifestRel, true, func(m map[string]any) { m["mcpServers"] = "./mcp.json" }),
		"D34: the plugin is a CLI, never an MCP server",
	},
	{
		"d_option_loses_its_title", checkUserConfig,
		editUserConfig(func(uc map[string]any) {
			if opt, ok := uc["team_inbound"].(map[string]any); ok {
				delete(opt, "title")
			}
		}),
		"an option without a title shows nothing in the listing",
	},
	{
		"d_boolean_option_defaults_to_a_string", checkUserConfig,
		editUserConfig(func(uc map[string]any) {
			if opt, ok := uc["share_workspace_label"].(map[string]any); ok {
				opt["default"] = "false"
			}
		}),
		"a default whose type does not match its declared type is a runtime surprise",
	},
	{
		"e_hook_grows_a_matcher", checkHooks,
		editHookMap(func(hooks map[string]any) {
			if g := firstGroup(hooks, "SessionStart"); g != nil {
				g["matcher"] = "startup"
			}
		}),
		"a matcher would drop the clear, resume and fork sources",
	},
	{
		"e_hook_command_becomes_a_bare_name", checkHooks,
		editHookMap(func(hooks map[string]any) {
			if h := firstHook(hooks, "UserPromptSubmit"); h != nil {
				h["command"] = "brigade"
			}
		}),
		"hooks do not get the plugin's bin/ on their PATH",
	},
	{
		"e_hook_args_word_is_wrong", checkHooks,
		editHookMap(func(hooks map[string]any) {
			if h := firstHook(hooks, "SessionEnd"); h != nil {
				h["args"] = []any{"hook", "close"}
			}
		}),
		"the second word selects the hook subcommand",
	},
	{
		"e_an_event_is_dropped", checkHooks,
		editHookMap(func(hooks map[string]any) { delete(hooks, "SessionEnd") }),
		"all three lifecycle events must be wired",
	},
	{
		"e_hook_timeout_is_removed", checkHooks,
		editHookMap(func(hooks map[string]any) {
			if h := firstHook(hooks, "SessionStart"); h != nil {
				delete(h, "timeout")
			}
		}),
		"the 60 s SessionStart timeout is the first-use download budget",
	},
	{
		"f_marketplace_entry_pins_a_version", checkMarketplace,
		editManifest(marketplaceRel, true, func(m map[string]any) {
			if plugins, ok := m["plugins"].([]any); ok && len(plugins) == 1 {
				if entry, ok := plugins[0].(map[string]any); ok {
					entry["version"] = "0.0.0"
				}
			}
		}),
		"make release bumps only plugin.json and VERSION, so a marketplace version drifts on the first release",
	},
	{
		"f_marketplace_entry_names_another_directory", checkMarketplace,
		editManifest(marketplaceRel, true, func(m map[string]any) {
			if plugins, ok := m["plugins"].([]any); ok && len(plugins) == 1 {
				if entry, ok := plugins[0].(map[string]any); ok {
					entry["source"] = "./plugin"
				}
			}
		}),
		"the entry names the plugin's directory at a release's commit (work item 543), not the default branch's",
	},
	{
		"f_marketplace_loses_the_brigade_entry", checkMarketplace,
		editManifest(marketplaceRel, true, func(m map[string]any) {
			if plugins, ok := m["plugins"].([]any); ok && len(plugins) == 1 {
				if entry, ok := plugins[0].(map[string]any); ok {
					entry["name"] = "something-else"
				}
			}
		}),
		"the marketplace must list the brigade plugin under the name the docs install",
	},
	{
		"g_team_messaging_loses_allowed_tools", checkSkills,
		dropFrontmatterLine("plugin/skills/team-messaging/SKILL.md", "allowed-tools"),
		"without the declaration D20's grant does not exist and every reply prompts",
	},
	{
		"g_team_messaging_loses_the_doing_sentence", checkSkills,
		replaceInFile("plugin/skills/team-messaging/SKILL.md", "subagents never do.", "subagents may too."),
		"the frontmatter is the one card-25 text every mode and every subagent sees; its wording is pinned",
	},
	{
		"g_skill_name_stops_matching_its_directory", checkSkills,
		replaceInFile("plugin/skills/setup/SKILL.md", "name: setup", "name: setup-old"),
		"a declared name is the command after the colon; it must be the directory name the docs use",
	},
	{
		"g_skill_declares_an_unknown_frontmatter_field", checkSkills,
		insertFrontmatterLine("plugin/skills/setup/SKILL.md", "user-invocable: true", "not-a-real-field: nonsense"),
		"`claude plugin validate --strict` accepts any frontmatter key, so a misspelt one would be silently dropped",
	},
}

// TestManifestChecksPassOnAnUnmutatedCopy is the positive control for every mutation case below: if the copy
// helper itself were broken, each mutation would "fail" for the wrong reason and the whole suite would be
// vacuous.
func TestManifestChecksPassOnAnUnmutatedCopy(t *testing.T) {
	root := copyManifestTree(t)
	for _, c := range manifestChecks {
		var rec recorder
		c.fn(&rec, root)
		if len(rec.msgs) != 0 {
			t.Errorf("%s reported %d problem(s) on an unmutated copy: %s", c.name, len(rec.msgs), strings.Join(rec.msgs, "; "))
		}
	}
}

func TestManifestChecksFailOnAMutatedCopy(t *testing.T) {
	for _, m := range manifestMutations {
		t.Run(m.name, func(t *testing.T) {
			root := copyManifestTree(t)
			m.mutate(t, root)
			var rec recorder
			m.check(&rec, root)
			if len(rec.msgs) == 0 {
				t.Fatalf("the mutation changed nothing the check can see, so the check is vacuous (%s)", m.because)
			}
			t.Logf("caught: %s", strings.Join(rec.msgs, "; "))
		})
	}
}
