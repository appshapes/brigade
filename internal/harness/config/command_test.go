//go:build !windows

package config_test

import (
	"errors"
	"path/filepath"
	"slices"
	"strconv"
	"strings"
	"testing"

	"github.com/appshapes/brigade/internal/harness/config"
	"github.com/appshapes/brigade/internal/harness/sessionmap"
	"github.com/appshapes/brigade/internal/protocol"
)

// tree is a process table for CommandEnviron: each pid's parent.
type tree map[int]int

// names are the kernel names of a tree's processes; a pid it does not
// hold is a shell.
type names map[int]string

// processOf answers from tr and its names as procutil.Lookup does.
func (tr tree) processOf(n names) config.ProcessOf {
	return func(pid int) (string, int, bool) {
		parent, ok := tr[pid]
		if !ok {
			return "", 0, false
		}
		name, named := n[pid]
		if !named {
			name = "zsh"
		}
		return name, parent, true
	}
}

// refusedFor checks err is a config refusal with reason, whose message
// names each of hosts.
func refusedFor(t *testing.T, err error, reason string, hosts ...string) {
	t.Helper()
	var perr *protocol.Error
	if !errors.As(err, &perr) || perr.Code != protocol.CodeConfig || perr.Details["reason"] != reason {
		t.Fatalf("err = %v, want config %s", err, reason)
	}
	for _, name := range hosts {
		if !strings.Contains(perr.Message, name) {
			t.Errorf("the refusal does not name %s: %q", name, perr.Message)
		}
	}
}

// plantCodex registers a Codex CLI session under home as the hook writes
// it: the map keyed by the thread, the pointer, and hostProcess as the
// process its life is (the hook's parent: the TUI embedded, the app-server
// in daemon mode; measured on 0.166.0, work item 539).
func plantCodex(t *testing.T, home string, hostProcess int) {
	t.Helper()
	stateDir, err := config.BrigadeStateDir([]string{"HOME=" + home, "CODEX_THREAD_ID=" + codexID})
	if err != nil {
		t.Fatal(err)
	}
	m := codexMap()
	m.HostProcessPID = hostProcess
	writeMap(t, stateDir, m)
	s := sessionmap.Store{StateDir: stateDir}
	if err := s.WriteByHost("codex", codexID, &sessionmap.ByHost{HostPID: m.ClaudePID, BrigadeSessionID: m.BrigadeSessionID}); err != nil {
		t.Fatal(err)
	}
}

// TestACommandBelongsToItsNearestHostAncestor pins Rjae's ruling C3 of
// 2026-12-14 (work item 539): a command that carries two hosts' markers
// is the session's whose host process is its nearest ancestor, and is
// handed that session's marker alone; where no ancestor is one of them,
// it is refused with ambiguous_host and keeps its environment. The trees
// are the shapes measured that day on Codex CLI 0.166.0 inside a Claude
// Code session (the claude process 17840 in each).
func TestACommandBelongsToItsNearestHostAncestor(t *testing.T) {
	t.Parallel()
	const claude = 17840
	cases := []struct {
		name string
		// codexHost is the Codex session's recorded host process, 0 for
		// none registered.
		codexHost int
		tree      tree
		names     names
		self      int
		want      config.Host // "" for a refusal
		reason    string      // the refusal's reason
	}{
		{
			name:      "codex exec: the command descends from codex, which descends from claude",
			codexHost: 42090,
			tree:      tree{500: 42090, 42090: 42088, 42088: claude, claude: 17838, 17838: 1},
			names:     names{42090: "codex", 42088: "zsh", claude: "claude"},
			self:      500,
			want:      config.HostCodex,
		},
		{
			name:      "codex embedded in tmux: the TUI is the hook's parent and the command's",
			codexHost: 32624,
			tree:      tree{500: 499, 499: 32624, 32624: 10482, 10482: 1},
			names:     names{32624: "codex", 10482: "tmux"},
			self:      500,
			want:      config.HostCodex,
		},
		{
			name:      "codex daemon mode: the app-server is the hook's parent and the command's",
			codexHost: 42310,
			tree:      tree{500: 42310, 42310: 42247, 42247: 10482, 10482: 1},
			names:     names{42310: "codex", 42247: "codex", 10482: "tmux"},
			self:      500,
			want:      config.HostCodex,
		},
		{
			name:      "claude code inside codex: claude is nearer than the codex daemon",
			codexHost: 42310,
			tree:      tree{500: 499, 499: claude, claude: 498, 498: 42310, 42310: 1},
			names:     names{claude: "claude", 42310: "codex"},
			self:      500,
			want:      config.HostClaude,
		},
		{
			name:      "a command of the outer claude code session that inherited a codex thread id",
			codexHost: 42310,
			tree:      tree{500: 499, 499: claude, claude: 1},
			names:     names{claude: "claude"},
			self:      500,
			want:      config.HostClaude,
		},
		{
			name:      "codex with its hooks untrusted inside claude code: codex's session, not registered",
			codexHost: 0,
			tree:      tree{500: 499, 499: 32624, 32624: 32600, 32600: claude, claude: 1},
			names:     names{32624: "codex", claude: "claude"},
			self:      500,
			reason:    config.ReasonNotRegistered,
		},
		{
			name:      "a detached codex daemon with no codex session registered: codex's, not registered",
			codexHost: 0,
			tree:      tree{500: 33994, 33994: 1},
			names:     names{33994: "codex"},
			self:      500,
			reason:    config.ReasonNotRegistered,
		},
		{
			name:      "no ancestor is a host process",
			codexHost: 42310,
			tree:      tree{500: 499, 499: 1},
			self:      500,
			reason:    config.ReasonAmbiguousHost,
		},
		{
			name:      "the process table cannot be read",
			codexHost: 42310,
			tree:      tree{},
			self:      500,
			reason:    config.ReasonAmbiguousHost,
		},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			t.Parallel()
			home := t.TempDir()
			if tc.codexHost > 0 {
				plantCodex(t, home, tc.codexHost)
			}
			environ := []string{"HOME=" + home, "PATH=/usr/bin", "CLAUDE_PID=" + strconv.Itoa(claude), "CODEX_THREAD_ID=" + codexID}
			got, err := config.CommandEnviron(environ, tc.self, tc.tree.processOf(tc.names))
			if tc.want == "" {
				hosts := []string{"Codex CLI"}
				if tc.reason == config.ReasonAmbiguousHost {
					hosts = append(hosts, "Claude Code")
				}
				refusedFor(t, err, tc.reason, hosts...)
				if !slices.Equal(got, environ) {
					t.Errorf("a refused command's environment changed: %q", got)
				}
				return
			}
			if err != nil {
				t.Fatalf("CommandEnviron: %v", err)
			}
			if host := config.HostOf(got); host != tc.want {
				t.Fatalf("the command is %q's, want %q's: %q", host, tc.want, got)
			}
			if !slices.Contains(got, "HOME="+home) || !slices.Contains(got, "PATH=/usr/bin") {
				t.Errorf("the command lost a variable that is no marker: %q", got)
			}
		})
	}
}

// TestOneMarkerReadsNoProcess: with one host's marker, or none, nothing is
// decided and no process is read, so the plain case costs nothing.
func TestOneMarkerReadsNoProcess(t *testing.T) {
	t.Parallel()
	for _, environ := range [][]string{
		{"HOME=/h"},
		{"HOME=/h", "CLAUDE_PID=17840"},
		{"HOME=/h", "CODEX_THREAD_ID=" + codexID},
		{"HOME=/h", "GROK_SESSION_ID=" + grokID, "CODEX_THREAD_ID="},
	} {
		got, err := config.CommandEnviron(environ, 500, func(int) (string, int, bool) {
			t.Fatalf("a process was read for %q", environ)
			return "", 0, false
		})
		if err != nil || !slices.Equal(got, environ) {
			t.Fatalf("CommandEnviron(%q) = %q, %v", environ, got, err)
		}
	}
}

// TestTheAncestryWalkIsBounded: a cycle in the process table, or a pid
// reused into a loop, ends after MaxAncestry reads and is refused.
func TestTheAncestryWalkIsBounded(t *testing.T) {
	t.Parallel()
	home := t.TempDir()
	plantCodex(t, home, 42310)
	reads := 0
	cycle := func(pid int) (string, int, bool) {
		reads++
		if pid == 600 {
			return "zsh", 601, true
		}
		return "zsh", 600, true
	}
	_, err := config.CommandEnviron([]string{"HOME=" + home, "CLAUDE_PID=17840", "CODEX_THREAD_ID=" + codexID}, 600, cycle)
	if err == nil {
		t.Fatal("a cycle was not refused")
	}
	if reads != config.MaxAncestry {
		t.Fatalf("the walk read %d parents, want %d", reads, config.MaxAncestry)
	}
}

// TestTheWinnerResolvesItsOwnSession: the environment handed on resolves
// the Codex session from its own state, so a command of a Codex session
// started inside Claude Code reads the Codex map, not the Claude Code one.
func TestTheWinnerResolvesItsOwnSession(t *testing.T) {
	t.Parallel()
	home := t.TempDir()
	plantCodex(t, home, 42310)
	environ := []string{"HOME=" + home, "CLAUDE_PID=17840", "CODEX_THREAD_ID=" + codexID}
	got, err := config.CommandEnviron(environ, 500, tree{500: 42310, 42310: 1}.processOf(names{42310: "codex"}))
	if err != nil {
		t.Fatal(err)
	}
	stateDir, err := config.BrigadeStateDir(got)
	if err != nil {
		t.Fatal(err)
	}
	if want := filepath.Join(home, ".local", "state", "brigade"); stateDir != want {
		t.Fatalf("state dir %q, want %q", stateDir, want)
	}
	m, err := config.Session(got, stateDir)
	if err != nil {
		t.Fatalf("Session: %v", err)
	}
	if m.Harness != string(config.HostCodex) || m.ClaudeSessionID != codexID {
		t.Fatalf("Session = %+v", *m)
	}
}

// TestAHostsNameNeverNamesASession holds what ADR 0053 lets a kernel name
// do: say that a session of its host is there, never which. A Codex
// session is registered, but the command's nearest host ancestor is
// another codex process, which no registered session keeps: the command
// is refused as not registered, and is not handed the registered
// session's environment.
func TestAHostsNameNeverNamesASession(t *testing.T) {
	t.Parallel()
	home := t.TempDir()
	plantCodex(t, home, 42310)
	environ := []string{"HOME=" + home, "CLAUDE_PID=17840", "CODEX_THREAD_ID=" + codexID}
	got, err := config.CommandEnviron(environ, 500,
		tree{500: 499, 499: 777, 777: 42310, 42310: 17840, 17840: 1}.processOf(names{777: "codex", 42310: "codex", 17840: "claude"}))
	refusedFor(t, err, config.ReasonNotRegistered, "Codex CLI")
	if !slices.Equal(got, environ) {
		t.Errorf("a refused command's environment changed: %q", got)
	}
}

// TestAnUnregisteredGrokInsideClaudeCodeIsNotClaudeCodes: Grok Build
// refuses to register beside another host's marker (ruling H-c), so its
// model's commands find no Grok session; procutil's pinned names for its
// TUI still tell that one is there. The pinned names are the hook
// parent's, measured; that the TUI is also above a model's command is not
// measured (ADR 0053).
func TestAnUnregisteredGrokInsideClaudeCodeIsNotClaudeCodes(t *testing.T) {
	t.Parallel()
	environ := []string{"HOME=" + t.TempDir(), "CLAUDE_PID=17840", "GROK_SESSION_ID=" + grokID}
	_, err := config.CommandEnviron(environ, 500,
		tree{500: 499, 499: 900, 900: 17840, 17840: 1}.processOf(names{900: "grok", 17840: "claude"}))
	refusedFor(t, err, config.ReasonNotRegistered, "Grok Build")
}

// TestANameCountsOnlyForAPresentMarker: a codex process above a command
// that carries no Codex marker is nothing to it; the walk goes on to the
// session the command's markers name.
func TestANameCountsOnlyForAPresentMarker(t *testing.T) {
	t.Parallel()
	environ := []string{"HOME=" + t.TempDir(), "CLAUDE_PID=17840", "GROK_SESSION_ID=" + grokID}
	got, err := config.CommandEnviron(environ, 500,
		tree{500: 499, 499: 900, 900: 17840, 17840: 1}.processOf(names{900: "codex", 17840: "claude"}))
	if err != nil {
		t.Fatal(err)
	}
	if host := config.HostOf(got); host != config.HostClaude {
		t.Fatalf("the command is %q's, want Claude Code's", host)
	}
}

// TestAnUnregisteredAntigravityInsideClaudeCodeIsNotClaudeCodes:
// Antigravity CLI refuses to register beside another host's marker (ruling
// H-c); its `agy` process, reported as its shell's parent, tells that a
// session of it is there.
func TestAnUnregisteredAntigravityInsideClaudeCodeIsNotClaudeCodes(t *testing.T) {
	t.Parallel()
	environ := []string{"HOME=" + t.TempDir(), "CLAUDE_PID=17840", "ANTIGRAVITY_CONVERSATION_ID=" + codexID}
	_, err := config.CommandEnviron(environ, 500,
		tree{500: 900, 900: 17840, 17840: 1}.processOf(names{900: "agy", 17840: "claude"}))
	refusedFor(t, err, config.ReasonNotRegistered, "Antigravity CLI")
}

// TestTheGapOfAHostWhoseNamesAreNotMeasured pins the gap ADR 0053 leaves
// open for Muse Code: its kernel names are not measured, so an
// unregistered Muse session inside Claude Code is not seen, and its
// model's commands act as the Claude Code session, as they did before the
// ADR. Measuring its name and adding it to the host table closes it, and
// turns this test's expectation around.
func TestTheGapOfAHostWhoseNamesAreNotMeasured(t *testing.T) {
	t.Parallel()
	environ := []string{"HOME=" + t.TempDir(), "CLAUDE_PID=17840", "MUSE_SESSION_ID=" + museID}
	got, err := config.CommandEnviron(environ, 500,
		tree{500: 499, 499: 900, 900: 17840, 17840: 1}.processOf(names{900: "muse", 17840: "claude"}))
	if err != nil {
		t.Fatal(err)
	}
	if host := config.HostOf(got); host != config.HostClaude {
		t.Fatalf("the command is %q's, want Claude Code's (the gap)", host)
	}
}
