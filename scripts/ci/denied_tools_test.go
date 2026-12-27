//go:build !windows

package ci_test

// The step of claude.yml that names the tools a fixer's session was denied (work item 450, ADR 0049): its
// script runs here for real, as GitHub runs a step (bash with -e and pipefail), against made-up execution
// files of the shape the action writes. The log it prints is public, so what it prints is held: tool names
// only, never an input, each cut to a name's characters and to 80 of them, at most 20.

import (
	"encoding/json/v2"
	"errors"
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"strings"
	"testing"

	"github.com/appshapes/brigade/internal/testutil"
)

const (
	deniedToolsStep = "      - name: Name the tools the agent was denied\n"
	// deniedToolsMarker is in every input of the made-up files and must never be printed.
	deniedToolsMarker = "quillwort"
)

// deniedToolsBlock returns the step's lines, from its name to the next step, and its run script with the
// step's indentation taken off.
func deniedToolsBlock(t *testing.T) (step, script string) {
	t.Helper()
	body, err := os.ReadFile(filepath.Join(testutil.RepoRoot(t), ".github", "workflows", "claude.yml"))
	if err != nil {
		t.Fatal(err)
	}
	_, rest, found := strings.Cut(string(body), "\n"+deniedToolsStep)
	if !found {
		t.Fatalf("claude.yml has no step %q", strings.TrimSpace(deniedToolsStep))
	}
	var stepLines, runLines []string
	inRun := false
	for _, line := range strings.Split(rest, "\n") {
		if strings.HasPrefix(line, "      - ") || (strings.TrimSpace(line) != "" && !strings.HasPrefix(line, "        ")) {
			break
		}
		stepLines = append(stepLines, line)
		switch {
		case line == "        run: |":
			inRun = true
		case inRun && (strings.TrimSpace(line) == "" || strings.HasPrefix(line, "          ")):
			runLines = append(runLines, strings.TrimPrefix(line, "          "))
		case inRun:
			inRun = false
		}
	}
	if len(runLines) == 0 {
		t.Fatalf("the step %q has no `run: |` block", strings.TrimSpace(deniedToolsStep))
	}
	return strings.Join(stepLines, "\n"), strings.Join(runLines, "\n") + "\n"
}

// runDeniedTools runs the step's script with EXECUTION_FILE set to file.
func runDeniedTools(t *testing.T, script, file string) (string, int) {
	t.Helper()
	if _, err := exec.LookPath("jq"); err != nil {
		if os.Getenv("CI") != "" {
			t.Fatal("jq is not on PATH; GitHub's runner has it, and the step needs it")
		}
		t.Skip("jq is not installed here; CI runs this test")
	}
	//nolint:gosec // G204: the script is the step's own, read from the repository's claude.yml
	cmd := exec.CommandContext(t.Context(), "bash", "--noprofile", "--norc", "-eo", "pipefail", "-c", script)
	cmd.Env = []string{"PATH=" + os.Getenv("PATH"), "EXECUTION_FILE=" + file}
	out, err := cmd.CombinedOutput()
	code := 0
	var exitErr *exec.ExitError
	if errors.As(err, &exitErr) {
		code = exitErr.ExitCode()
	} else if err != nil {
		t.Fatal(err)
	}
	return string(out), code
}

func writeExecutionFile(t *testing.T, messages []any) string {
	t.Helper()
	body, err := json.Marshal(messages)
	if err != nil {
		t.Fatal(err)
	}
	path := filepath.Join(t.TempDir(), "claude-execution-output.json")
	if err := os.WriteFile(path, body, 0o600); err != nil {
		t.Fatal(err)
	}
	return path
}

func TestDeniedToolsStepHoldsNoTokenAndNeverFailsTheJob(t *testing.T) {
	t.Parallel()
	step, _ := deniedToolsBlock(t)
	for _, want := range []string{
		"        continue-on-error: true",
		"steps.claude.outcome == 'failure'",
		"        env:\n          EXECUTION_FILE: ${{ steps.claude.outputs.execution_file }}\n        run: |",
	} {
		if !strings.Contains(step, want) {
			t.Errorf("the step does not carry %q:\n%s", want, step)
		}
	}
	for _, banned := range []string{"secrets.", "github.token", "GH_TOKEN", "GITHUB_TOKEN", "upload-artifact", "tool_input", "uses:"} {
		if strings.Contains(step, banned) {
			t.Errorf("the step carries %q: it holds no token and no secret, prints no input and uploads nothing", banned)
		}
	}
}

func TestDeniedToolsStepPrintsNamesOnly(t *testing.T) {
	t.Parallel()
	_, script := deniedToolsBlock(t)
	input := map[string]any{"file_path": "/runner/" + deniedToolsMarker + ".md", "command": "echo " + deniedToolsMarker}
	denial := func(name string) map[string]any {
		return map[string]any{"tool_name": name, "tool_use_id": "toolu_" + deniedToolsMarker, "tool_input": input}
	}
	denials := []any{
		denial("Edit"),
		denial("mcp__github_comment__update_claude_comment"),
		denial("Bash\x1b[31m;$(id)\n`x` | y"),
		denial(strings.Repeat("A", 200)),
		map[string]any{"tool_name": 42, "tool_input": input},
		map[string]any{"tool_input": input},
		"not an object",
	}
	for i := range 25 {
		denials = append(denials, denial("Tool"+strings.Repeat("x", i)))
	}
	file := writeExecutionFile(t, []any{
		map[string]any{"type": "system", "subtype": "init", "cwd": "/runner/" + deniedToolsMarker},
		map[string]any{"type": "assistant", "message": map[string]any{"content": []any{map[string]any{"type": "tool_use", "name": "Edit", "input": input}}}},
		map[string]any{"type": "result", "subtype": "success", "is_error": true, "result": deniedToolsMarker, "permission_denials": denials},
	})
	out, code := runDeniedTools(t, script, file)
	if code != 0 {
		t.Fatalf("exit %d:\n%s", code, out)
	}
	if strings.Contains(out, deniedToolsMarker) {
		t.Fatalf("an input reached the log:\n%s", out)
	}
	lines := strings.Split(strings.TrimRight(out, "\n"), "\n")
	if lines[0] != "tools denied in this session: 32" {
		t.Errorf("the count line is %q, want every denial counted (32)", lines[0])
	}
	named := lines[1:]
	if len(named) != 20 {
		t.Errorf("%d names printed, want at most 20:\n%s", len(named), out)
	}
	nameShape := regexp.MustCompile(`^denied: [A-Za-z0-9_.:-]{1,80}$`)
	for _, line := range named {
		if !nameShape.MatchString(line) {
			t.Errorf("a printed line is not a name of a tool's characters, at most 80: %q", line)
		}
	}
	for _, want := range []string{"denied: Edit", "denied: mcp__github_comment__update_claude_comment", "denied: Bash31midxy", "denied: " + strings.Repeat("A", 80)} {
		if !strings.Contains(out, want+"\n") {
			t.Errorf("the output does not carry the line %q:\n%s", want, out)
		}
	}
}

func TestDeniedToolsStepSaysSoWhenThereIsNothingToName(t *testing.T) {
	t.Parallel()
	_, script := deniedToolsBlock(t)
	noDenials := writeExecutionFile(t, []any{map[string]any{"type": "result", "subtype": "success", "is_error": false}})
	notJSON := filepath.Join(t.TempDir(), "claude-execution-output.json")
	if err := os.WriteFile(notJSON, []byte("{"+deniedToolsMarker), 0o600); err != nil {
		t.Fatal(err)
	}
	for _, tc := range []struct{ name, file, want string }{
		{"no file named", "", "no execution file: no denied tool to name"},
		{"a file that is not there", filepath.Join(t.TempDir(), "missing.json"), "no execution file: no denied tool to name"},
		{"a session with no denial", noDenials, "tools denied in this session: 0"},
		{"a file that is not JSON", notJSON, "the execution file is not what the action writes: no denied tool named"},
	} {
		t.Run(tc.name, func(t *testing.T) {
			t.Parallel()
			out, code := runDeniedTools(t, script, tc.file)
			if code != 0 || !strings.Contains(out, tc.want) || strings.Contains(out, "denied: ") || strings.Contains(out, deniedToolsMarker) {
				t.Errorf("exit %d, output:\n%s\nwant exit 0, %q, no name and no input", code, out, tc.want)
			}
		})
	}
}
