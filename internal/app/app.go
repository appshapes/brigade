// Package app is the multi-call dispatch seam of the shipped `brigade`
// binary: one process image serving the human command table, the Claude
// Code lifecycle hooks, the detached watcher and the bundled adapters
// (D35, 7.1).
//
// Run takes its streams and its environment as arguments so that the whole
// binary can be driven from a test without a subprocess, and so that
// nothing under internal/ has to name os.Stdout, os.Exit or os.Getenv
// (7.3). There is deliberately no app.Main() wrapper: it would have to name
// os.Stdout, and the stdout discipline puts that in package main only.
package app

import (
	"io"
	"os"

	restadapter "github.com/appshapes/brigade/internal/adapters/rest"
	"github.com/appshapes/brigade/internal/adapters/supabase"
	"github.com/appshapes/brigade/internal/cli"
	"github.com/appshapes/brigade/internal/harness/config"
	"github.com/appshapes/brigade/internal/harness/hook"
	"github.com/appshapes/brigade/internal/harness/watch"
	"github.com/appshapes/brigade/internal/procutil"
)

// Run executes one invocation and returns the process exit status.
//
// args excludes the program name: pass os.Args[1:]. argv[0] is deliberately
// not consulted, because the bootstrap ends in `exec "$target" "$@"` and so
// argv[0] is the version-stamped cache path on every legitimate call (6.4).
//
// environ is the process environment in os.Environ() form; commands read
// configuration from it rather than from os.Getenv, which is the static
// half of the environment-isolation rule of 3.2.
func Run(args []string, stdin io.Reader, stdout, stderr io.Writer, environ []string) int {
	return RunWith(args, stdin, stdout, stderr, environ, hook.RealDeps())
}

// RunWith is Run with the hooks' dependencies given. Only a test of the
// whole binary gives its own: whether a hook answers there must not be for a
// busy machine to decide, by how much of its budget was left.
func RunWith(args []string, stdin io.Reader, stdout, stderr io.Writer, environ []string, hooks hook.Deps) int {
	streams := cli.Streams{In: stdin, Out: stdout, Err: stderr}

	// The multi-call branches. They are intercepted before the human
	// command table because each needs process-level machinery the table
	// has no place for: a hook must never fail its session (6.3: every
	// subcommand exits 0 on every failure, with its context on stdout and
	// its diagnostic on stderr), the watcher detaches with Setsid and
	// writes nothing to its stdout (6.6), and an adapter speaks BAP/1 on
	// stdio rather than human output (4.1). Each gets the REAL process
	// streams and the environment as given, and its production
	// dependencies: the hook's clock, watcher spawner, registry, settings
	// reader and PATH search; the watcher's process facts, signals,
	// socket poster and schedules.
	if len(args) > 0 {
		if cmd, ok := cli.LookupMultiCall(args[0]); ok {
			switch cmd.Name {
			case adapterEntry:
				return runAdapter(cmd, args[1:], stdin, stdout, stderr, environ)
			case syncAdapterEntry:
				return runSyncAdapter(cmd, args[1:], stdin, stdout, stderr, environ)
			case hookEntry:
				return hook.Run(args[1:], streams, environ, hooks)
			case watchEntry:
				return watch.Run(args[1:], streams, environ, watch.RealDeps())
			}
			return cli.NotImplemented(cmd, args, streams)
		}
	}

	// No argument at all, in a hook's place: a host ran a hook and dropped
	// its words (hook.BareCall, ADR 0017). A hook must never fail its
	// session, so nothing is done and nothing is written, least of all to
	// stdout, which a hook's host reads. Anywhere else the command table
	// answers with its usage error.
	if len(args) == 0 && hook.BareCall(stdin, environ) {
		return cli.ExitOK
	}

	// A command whose environment carries two harnesses' markers belongs
	// to the session whose host process is its nearest ancestor (work item
	// 539, C3); where none is, the command is refused, help and version
	// aside.
	environ, refusal := config.CommandEnviron(environ, os.Getpid(), processOf)
	return cli.DispatchIn(args, streams, environ, refusal)
}

// processOf is pid's kernel name and parent, for config.CommandEnviron.
func processOf(pid int) (string, int, bool) {
	info, err := procutil.Lookup(pid)
	if err != nil || !info.Exists || info.ParentPID <= 0 {
		return "", 0, false
	}
	return info.Command, info.ParentPID, true
}

// The multi-call words (6.4): the hidden entrypoints hooks.json, the
// SessionStart hook and the adapter_command resolution use.
const (
	// adapterEntry is the hidden multi-call word of D26: `brigade adapter
	// <name> <group> <verb> …`.
	adapterEntry = "adapter"
	// hookEntry is `brigade hook session-start|prompt|stop|session-end`
	// (6.3), and `brigade hook follow`, the child a prompt hook starts to
	// follow a team that moved (work item 327).
	hookEntry = "hook"
	// watchEntry is `brigade watch [--sink <file> | --host codex]`, the detached watcher
	// the SessionStart and prompt hooks start (6.6).
	watchEntry = "watch"
	// syncAdapterEntry is `brigade sync-adapter <name> <verb>`, a bundled
	// sync adapter the watcher and `brigade sync status` spawn (folder-sync
	// plan §4.3, docs/sync-adapters.md).
	syncAdapterEntry = "sync-adapter"
)

// The bundled adapter names: `supabase`, the adapter for a Supabase
// backend, and `rest`, the adapter for a server that implements
// docs/backend-rest-v1.md.
const (
	bundledSupabase = "supabase"
	bundledRest     = "rest"
)

// runAdapter hands `brigade adapter supabase …` and `brigade adapter rest
// …` to that bundled adapter's Run seam with the REAL process streams —
// stdin included, because adapterkit.ReadInput's terminal refusal and the
// team commands' --prompt path both test the descriptor — and the
// environment as given. The adapter speaks BAP/1 on stdout from here on:
// its own poison scan, flag rules and 4.3 envelopes apply, not the human
// command table's. A missing or unknown adapter name is `usage` through
// the table's own reporter, so nothing here ever names os.Stdout.
func runAdapter(cmd cli.Command, rest []string, stdin io.Reader, stdout, stderr io.Writer, environ []string) int {
	if len(rest) > 0 {
		switch rest[0] {
		case bundledSupabase:
			return supabase.Run(rest[1:], stdin, stdout, stderr, environ)
		case bundledRest:
			return restadapter.Run(rest[1:], stdin, stdout, stderr, environ)
		}
	}
	streams := cli.Streams{In: stdin, Out: stdout, Err: stderr}
	if len(rest) == 0 {
		return cli.Usage(cmd, rest, streams, "adapter needs a name; the bundled adapters are `supabase` and `rest`")
	}
	return cli.Usage(cmd, rest, streams, "unknown adapter name; the bundled adapters are `supabase` and `rest`")
}

// runSyncAdapter hands `brigade sync-adapter <name> <verb>` to the bundled
// sync adapter of that name (cli.LookupSyncAdapter) with the REAL process
// streams, as runAdapter does for a backend adapter: from here on stdout
// is the sync-adapter protocol's one envelope. A missing or unknown name
// is `usage` through the table's own reporter.
func runSyncAdapter(cmd cli.Command, rest []string, stdin io.Reader, stdout, stderr io.Writer, environ []string) int {
	if len(rest) > 0 {
		if run, ok := cli.LookupSyncAdapter(rest[0]); ok {
			return run(rest[1:], stdin, stdout, stderr, environ)
		}
	}
	streams := cli.Streams{In: stdin, Out: stdout, Err: stderr}
	if len(rest) == 0 {
		return cli.Usage(cmd, rest, streams, "sync-adapter needs a name; the bundled sync adapter is `syncthing`")
	}
	return cli.Usage(cmd, rest, streams, "unknown sync adapter name; the bundled sync adapter is `syncthing`")
}
