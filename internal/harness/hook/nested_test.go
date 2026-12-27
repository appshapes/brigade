//go:build !windows

package hook

import (
	"bytes"
	"io/fs"
	"os"
	"path/filepath"
	"slices"
	"strconv"
	"strings"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/cli"
	"github.com/appshapes/brigade/internal/harness/config"
	"github.com/appshapes/brigade/internal/harness/sessionmap"
	"github.com/appshapes/brigade/internal/testutil"
)

// innerThread is the native id of a session started inside another's: a
// value of its own, so that nothing of the outer session's can match it.
const innerThread = "0199c0de-0000-7000-8000-0000000c0539"

// TestANestedCodexOrMuseHookIsItsOwnSession: a Codex CLI or Muse Code
// session started from a command of another harness's session inherits
// that harness's marker, and its hook names its own host on argv. The
// hook registers as the host its argv names, and the outer session's map,
// pointer and roster line stay as they were, byte for byte (Rjae's ruling
// of 2026-12-14, work item 539, H-c). Before it, the Codex hook under
// CLAUDE_PID rewrote the Claude Code session's map and sent a heartbeat
// for it, the Muse hook the same, and the Codex hook under GROK_SESSION_ID
// spoke Grok Build's protocol and registered nothing.
func TestANestedCodexOrMuseHookIsItsOwnSession(t *testing.T) {
	t.Parallel()
	for _, tc := range []struct {
		name  string
		outer config.Host
		inner config.Host
	}{
		{"Codex CLI inside Claude Code", config.HostClaude, config.HostCodex},
		{"Muse Code inside Claude Code", config.HostClaude, config.HostMuse},
		{"Codex CLI inside Grok Build", config.HostGrok, config.HostCodex},
	} {
		t.Run(tc.name, func(t *testing.T) {
			t.Parallel()
			inner := buildFixture(t, tc.inner)
			inner.nativeID = innerThread
			inner.spawner.watcherPID = testutil.NewSleeper(t)
			var outerEnv []string
			var outerFiles map[string][]byte
			var outerCalls func() int
			switch tc.outer { //nolint:exhaustive // the outer hosts the work item asks for
			case config.HostClaude:
				// A Claude Code session of its own, started by its own hook.
				outer := newFixture(t)
				outer.spawner.watcherPID = testutil.NewSleeper(t)
				if exit, _, errOut := outer.run(SubSessionStart, outer.startDoc("startup")); exit != 0 || !outer.mapExists() {
					t.Fatalf("the outer Claude Code session did not start: exit %d\n%s", exit, errOut)
				}
				// What its shell passes to a process it starts: its own
				// markers and directories. Its adapter option is left
				// out, so that each session's adapter calls land in its
				// own record.
				for _, kv := range outer.env() {
					if strings.HasPrefix(kv, "CLAUDE") && !strings.HasPrefix(kv, config.OptionAdapterCommand+"=") {
						outerEnv = append(outerEnv, kv)
					}
				}
				outerEnv = append(outerEnv, outer.dirs.Vars()...)
				outerFiles = treeOf(t, outer.stateDir)
				calls := len(outer.dump())
				if calls == 0 {
					t.Fatal("the outer session's start made no adapter call")
				}
				outerCalls = func() int { return len(outer.dump()) - calls }
				t.Cleanup(func() {
					if after := treeOf(t, outer.stateDir); !equalTrees(outerFiles, after) {
						t.Errorf("the outer Claude Code session's state changed: %v", changedFiles(outerFiles, after))
					}
				})
			case config.HostGrok:
				// A Grok Build session filed under the same HOME, as its
				// hook files one: the map by its key and the pointer
				// from its session id.
				const grokID = "0199bbbb-0000-7000-8000-00000000b539"
				grokPID := testutil.NewSleeper(t)
				store := inner.store()
				// The map is written as bytes: nothing of the inner hook
				// may read it, and the test asks only that it stays.
				mapPath, _ := store.ByPIDPath(grokPID)
				if err := os.MkdirAll(filepath.Dir(mapPath), 0o700); err != nil {
					t.Fatal(err)
				}
				grokMap := `{"claude_pid":` + strconv.Itoa(grokPID) + `,"claude_session_id":"` + grokID +
					`","brigade_session_id":"brigade-sess-grok","harness":"grok","session_name":"outer-grok"}`
				if err := os.WriteFile(mapPath, []byte(grokMap), 0o600); err != nil {
					t.Fatal(err)
				}
				if err := store.WriteByHost(string(config.HostGrok), grokID, &sessionmap.ByHost{
					HostPID: grokPID, BrigadeSessionID: "brigade-sess-grok", UpdatedAt: time.Now().UTC(),
				}); err != nil {
					t.Fatal(err)
				}
				pointerPath, _ := store.ByHostPath(string(config.HostGrok), grokID)
				outerFiles = map[string][]byte{mapPath: mustRead(t, mapPath), pointerPath: mustRead(t, pointerPath)}
				outerEnv = []string{config.GrokSessionIDVar + "=" + grokID}
				outerCalls = func() int { return 0 }
				t.Cleanup(func() {
					for path, before := range outerFiles {
						if after, err := os.ReadFile(path); err != nil || !bytes.Equal(before, after) {
							t.Errorf("the outer Grok Build session's %s changed (err %v)", filepath.Base(path), err)
						}
					}
				})
			}

			args := []string{SubSessionStart, "--host", string(tc.inner)}
			doc := inner.museStartDoc("default")
			if tc.inner == config.HostCodex {
				args = append(args, "--plugin-root", inner.dirs.PluginRoot)
				doc = inner.codexDoc("SessionStart", "startup")
			}
			inner.writeScript()
			var out, errOut bytes.Buffer
			exit := Run(args, cli.Streams{In: strings.NewReader(doc), Out: &out, Err: &errOut}, inner.env(outerEnv...), inner.deps)
			if exit != 0 {
				t.Fatalf("exit %d\n%s", exit, errOut.String())
			}
			m, err := inner.store().ReadByPID(inner.key())
			if err != nil {
				t.Fatalf("the inner %s session registered nothing: %v\nstdout %s\nstderr %s", tc.inner.Name(), err, out.String(), errOut.String())
			}
			if m.Harness != string(tc.inner) || m.ClaudeSessionID != innerThread {
				t.Errorf("the inner session registered as %q with session %q, want %q with %q", m.Harness, m.ClaudeSessionID, tc.inner, innerThread)
			}
			if !slices.Contains(inner.dumpVerbs(), "session register") {
				t.Errorf("the inner session's start called no session register: %v", inner.dumpVerbs())
			}
			if n := outerCalls(); n != 0 {
				t.Errorf("the inner start made %d adapter call(s) for the outer session: its roster line may have changed", n)
			}
		})
	}
}

// treeOf reads every file under dir, by path.
func treeOf(t *testing.T, dir string) map[string][]byte {
	t.Helper()
	files := map[string][]byte{}
	err := filepath.WalkDir(dir, func(path string, d fs.DirEntry, err error) error {
		if err != nil || d.IsDir() {
			return err
		}
		files[path] = mustRead(t, path)
		return nil
	})
	if err != nil {
		t.Fatal(err)
	}
	return files
}

func mustRead(t *testing.T, path string) []byte {
	t.Helper()
	data, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	return data
}

func equalTrees(a, b map[string][]byte) bool { return len(changedFiles(a, b)) == 0 }

// changedFiles names the files that are in one tree and not the other, or
// differ between them.
func changedFiles(a, b map[string][]byte) []string {
	var out []string
	for path, data := range a {
		if other, ok := b[path]; !ok || !bytes.Equal(data, other) {
			out = append(out, filepath.Base(path))
		}
	}
	for path := range b {
		if _, ok := a[path]; !ok {
			out = append(out, filepath.Base(path)+" (new)")
		}
	}
	slices.Sort(out)
	return out
}
