package config

import (
	"strings"

	"github.com/appshapes/brigade/internal/adapterkit"
	"github.com/appshapes/brigade/internal/protocol"
)

// MaxAncestry bounds the walk CommandEnviron makes from a command to its
// ancestors: deep enough for a terminal, a multiplexer, a harness, its
// daemon and their shells, and short enough that a cycle or a reused pid
// cannot keep it going.
const MaxAncestry = 64

// ProcessOf answers pid's kernel name and kernel parent, and false when
// pid is gone or cannot be read (procutil.Lookup's Command and ParentPID,
// in the shipped binary).
type ProcessOf func(pid int) (command string, parent int, ok bool)

// CommandEnviron decides which session a command belongs to when its
// environment carries the markers of two or more hosts (Rjae's ruling of
// 2026-12-14, work item 539, C3; ADR 0053): a harness started from
// another's terminal tool passes both markers to its model's commands.
// The command's nearest ancestor that is a host process decides:
//
//   - a registered session's host process (CLAUDE_PID, or the process a
//     pointed host's map keeps for liveness): the command is that
//     session's, and is handed environ with every other host's marker
//     taken out, so that each resolver after it (HostOf, Session,
//     StateKey, the directories) sees that session alone;
//   - a process whose kernel name is one a present marker's host is known
//     by (Host.KnownProcess) and which is no registered session's: the
//     command is that host's session, which is not registered, and it is
//     refused with `config` and details.reason not_registered. A name
//     never names the session: it only says that one is there.
//
// Where the ancestry it can read shows neither (it ends at pid 1, which in
// a PID namespace is the namespace's, or at a process it cannot read), the
// command is refused with `config` and details.reason ambiguous_host. Both refusals hand environ back as it
// was.
//
// With one marker or none nothing is read: environ comes back as it is.
// self is the command's own pid; processOf is asked at most MaxAncestry
// times.
func CommandEnviron(environ []string, self int, processOf ProcessOf) ([]string, error) {
	var present []Host
	for i := range hosts {
		if adapterkit.Getenv(environ, hosts[i].row.marker) != "" {
			present = append(present, hosts[i].host)
		}
	}
	if len(present) < 2 {
		return environ, nil
	}
	owner := map[int]Host{}
	for _, host := range present {
		if pid := hostProcess(host, WithoutOtherMarkers(host, environ)); pid > 1 {
			owner[pid] = host
		}
	}
	pid := self
	_, parent, ok := processOf(self)
	for reads := 1; ok && parent > 1 && parent != pid; reads++ {
		if host, found := owner[parent]; found {
			return WithoutOtherMarkers(host, environ), nil
		}
		if reads == MaxAncestry {
			break
		}
		command, next, nextOK := processOf(parent)
		if !nextOK {
			break
		}
		for _, host := range present {
			if host.KnownProcess(command) {
				return environ, unregisteredInner(host)
			}
		}
		pid, parent = parent, next
	}
	names := make([]string, 0, len(present))
	for _, host := range present {
		names = append(names, host.Name())
	}
	return environ, &protocol.Error{
		Code: protocol.CodeConfig,
		Message: "this command carries the session markers of " + strings.Join(names, " and ") +
			", and none of those sessions' processes was found among the ancestors that could be read, so which session it belongs to cannot be told; refusing to choose one",
		Details: map[string]string{"reason": ReasonAmbiguousHost},
	}
}

// unregisteredInner is the refusal of a command whose nearest host
// ancestor is a process of host that no registered session keeps.
func unregisteredInner(host Host) *protocol.Error {
	return notRegistered("this command runs inside a session of " + host.Name() + ", which is not registered with Brigade: " +
		"its hooks did not run there (the package is not installed or its hooks are not trusted, or the host refuses to register inside another harness's session); " +
		"the other session markers it carries are not used for it")
}

// hostProcess is the process a session of host lives in, as environ (with
// that host's marker alone) and its map say, 0 when it cannot be told:
// CLAUDE_PID on Claude Code; on a pointed host the process its map keeps
// for liveness (the hook's parent: the host process itself on Muse Code
// and Grok Build, the process the Codex CLI or Antigravity CLI hook ran
// under on those two).
func hostProcess(host Host, environ []string) int {
	if !host.Pointed() {
		pid, err := ClaudePID(environ)
		if err != nil {
			return 0
		}
		return pid
	}
	dir, err := BrigadeStateDir(environ)
	if err != nil {
		return 0
	}
	m, err := Session(environ, dir)
	if err != nil {
		return 0
	}
	return m.LivenessPID()
}
