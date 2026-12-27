# Set up a clone

```sh
git clone git@github.com:appshapes/brigade.git && cd brigade
make setup
```

`make setup` downloads the modules, installs the pinned golangci-lint and goreleaser into `./bin`, shellcheck
(Homebrew on macOS), writes `.env` from `.env.example` and sets `push.autoSetupRemote`. It stops if `gh` is missing
or logged out, or if Docker is not running. Go 1.27.5 is pinned in `go.mod` with no `toolchain` line: the release
job rebuilds from the tag with that toolchain and diffs against the committed checksums.

| For | You also need |
| --- | --- |
| `make test`, the gate, `make push` | nothing more |
| the live Supabase suites, `make e2e` | Docker, Node (`npx` runs the pinned Supabase CLI), `jq` |
| `make plugin-dev`, `make harness-smoke`, `make proof` | a logged-in `claude`, `jq`; `make proof` also `tmux` and the local stack |
| `make release`, `make release-dry-run`, `make checksums-check` | `gh`, logged in |
| `make plugin-check` | shellcheck; Docker for CI's 0.9.0 ([scripts/ci/README.md](../../../scripts/ci/README.md)) |
| `make muse-plugin-check`, `make muse-digest` | the same shellcheck, and no Muse Code: the check verifies `marketplace.json`'s digest and `muse-digest` rewrites it with the repository's own computation; with Muse installed, `make test` also has Muse install the package from the catalog, and `muse plugins validate ./muse/brigade` covers the schema half |
| `make codex-plugin-check` | nothing beyond POSIX sh and git; with the release tags fetched (`git fetch --tags`) the check also reads the pinned commit against them. A `codex plugin marketplace add <clone>` installs the last release's package from GitHub, not the clone's: [trying an unreleased package](../change/harness-packages.md#trying-an-unreleased-package) |
| the real-Syncthing tests | `syncthing` on `PATH` (`brew install syncthing`); measured with 2.1.5 |
| the Brigade Board, where the work items are | the Brigade plugin, this machine joined to the team, `syncthing` on `PATH` as long as the team's server is older than 0.11.0 ([Work from the Brigade Board](../contribute/work-items.md)) |

`make help` lists every target; a trailing ` (CI)` marks the ones a workflow step runs; the generated
[make targets](../reference/make-targets.md) page is the same list. Plans go in `.context/plans/`, ephemeral
scratch in `.ignored/` (gitignored).
