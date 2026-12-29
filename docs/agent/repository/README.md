# On this repository

The rules an agent follows when it changes Brigade. `CLAUDE.md` imports every page below, so a Claude Code
session has them before its first prompt; `AGENTS.md` lists them for a harness that reads no imports. Each page is
one subject and is the only place its rules live.

## If you want to

| If you want to | Go to |
| --- | --- |
| commit, push, read, start or finish a work item, place a plan or a scratch file | [Follow the conventions](#follow-the-conventions) |
| touch the protocol, stdout, a secret, a configuration directory or a dependency | [Keep the invariants](#keep-the-invariants) |
| know what must pass before a push | [Pass the gates](#pass-the-gates) |
| take a change from `master` to a release, to production and to a customer | [Release](#release) |
| add or change a page, a harness's pages, or the documentation gate | [Write documentation](#write-documentation) |
| touch the release-notes email, a scheduled job, the agents on a pull request or a pinned action | [Change the automation](#change-the-automation) |

## Follow the conventions

1. `master`, merges only, never rebase; `make push message="<work item>: <Imperative summary>"` or
   `/commit <work item>`, the number being the work item's on the team's Brigade Board. A merge conflict is
   the session's to resolve in place, never aborted and never handed back; on a runner an agent hands it back.
2. Plans in `.context/plans/`, scratch in `.ignored/`; a finished piece of work adds its execution-log row.
3. `/brigade:work-item-start <n>` takes a work item to Done, its steps governed by the conventions; one is finished
   when on `master` with CI green and nothing on it is open: then its scratch in `.ignored/` is removed, and the
   landing comment, the move to Done and the release that carries it follow, unasked. That release takes it off the lists
   (ADRs 0046 and 0095); otherwise closing is the owner's.

Details: [Conventions](conventions.md).

## Keep the invariants

1. Protocol v1 is frozen; a wire change moves the types, the schema, the suite and both adapters in one commit.
2. Stdout is protocol output; never a shell spawn; never a secret on argv, in a log or under the project.
3. `CLAUDE_CONFIG_DIR ?? ~/.claude`; in a session every inherited `BRIGADE_*` is ignored; harness and adapter
   stay apart; the shipped binary links only `docs/allowed-deps.txt`.

Details: [Invariants](invariants.md).

## Pass the gates

1. `make typecheck lint build test vuln deps-check schema-check tidy-check docs-check`; `make test-all` against the
   local stack before touching `supabase/`.
2. Never hand-edit the release pins; `make plugin-check` and its `muse-`, `codex-`, `grok-` and `antigravity-` siblings hold the
   package trees; shellcheck 0.9.0 through Docker before pushing shell.
3. Scripts that run outside the session strip `CLAUDE*` and `AI_AGENT` by prefix.

Details: [Gates](gates.md).

## Release

1. On `master`, on development, in a release, on production, at a customer: a session takes a change through each by
   the command that the page's table names.
2. An update of production and three other steps wait for the owner's word, as a decision on the board. When a release is cut is for the session that leads the others to say.
3. When a stage fails, the page's second table says what is so and what the session does.

Details: [Releasing](releasing.md).

## Write documentation

1. README → persona root → topic root → detail page; one `Details:` line names every leaf.
2. A harness is a registry entry and six pages; a plugin option is a row in `options.md`; a `make` help line is
   `make docs-generate`.
3. `make docs-check` fails on the shape, a broken link, an orphan, an undocumented option or a missing changelog
   section.

Details: [Documentation](documentation.md).

## Change the automation

1. Recipients of the release-notes email are a secret, never printed, committed or put on a work item.
2. A scheduled job is one workflow, named by its standing work item; no agent step holds a token that can write.
3. Only `anthropics/claude-code-action` is pinned by full SHA; every other action stays on its major tag.

Details: [Automation](automation.md).
