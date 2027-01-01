# Makefile for this repository
# Conventions: lowercase variable names; per-target `.PHONY`; `##` doc-comments scraped by `help`.

# ========== Variables (alphabetical) ==========

bin_dir            := bin
# The conformance suite builds every adapter child's environment FROM SCRATCH (plan 4.1 / its
# launcher forwards only PATH and TMPDIR), so an instrumented bin/brigade spawned by it never sees
# GOCOVERDIR and writes nothing — measured: `go tool covdata percent` answered "no applicable files
# found in input directories" on the run that produced this line. --env is the supported way in, and
# it is the reason `make test-integration` produces coverage at all.
cover_env          := $(if $(GOCOVERDIR),--env GOCOVERDIR=$(GOCOVERDIR),)
# Coverage across the process boundary (plan 9.4). BRIGADE_COVER=1 in the environment instruments
# bin/brigade with `go build -cover`, so the adapter children the conformance suite spawns write
# coverage into GOCOVERDIR and CI's `go tool covdata percent` reports what the integration run
# actually executed. Empty by default: -cover changes the artefact under test, and an instrumented
# binary run without GOCOVERDIR warns on stderr and writes nothing. `test-integration` depends on
# `build`, so the CI step's own BRIGADE_COVER=1 is enough to rebuild instrumented.
cover_flags        := $(if $(BRIGADE_COVER),-cover,)
dist_cross         := dist-cross
env_test           := .env.test
go_flags           := -trimpath -buildvcs=false
# -p 2 is a pin, not a tuning knob. `go test` defaults -p to GOMAXPROCS, so on a 16-core machine sixteen
# packages run at once, each under -race (TSan) and each spawning adapter children; the aggregate load pushes
# adapter calls past the harness's 3 s describe budget (adapterclient.DescribeTimeout) and the suite fails with
# "adapter did not finish within its deadline" in whichever packages lost the race that run — a different set
# each time, which is what made it read as unrelated flakes for so long.
#
# Measured 2026-09-18 on a 16-core macOS machine, whole tree:
#   -p 16 (the default)  6-7 failures across cmd/brigade, watch and e2e, varying per run
#   -p 4                 2 failures under `make test`; green twice as a bare `go test` — not reliable
#   -p 2                 green three runs for three, 206 s / 203 s / 203 s
# The pin keeps local runs in a regime the 3 s budget can actually meet instead of letting them scale with core
# count into one it cannot.
#
# CI is the one caller that overrides it (card 245): `ci.yml`'s `fast` job passes `go_test_p=4` on its 4 vCPU
# runner. Four packages on four cores is the load CI ran, green, before this pin existed (the default -p is
# GOMAXPROCS, 4 there), it is lighter than the six on six cores the macOS job ran until that card removed it,
# and it is nowhere near the sixteen-way concurrency measured above; at the pinned 2 the same runner spent
# 193 s in `go test` for 283 s of package time (run 42871717045). `go_test_p` is CI's variable, not a local
# knob, and it is a `:=` so that only a command line changes it, never an environment variable of that name.
#
# The budgets themselves (the 4.1 set in adapterclient) are deliberately frozen in what ships. What the tests build and run
# has them twenty times as long, by the build tag below, and flushes a file with the plain fsync (the owner's decision
# `827 07dfb464`, ADR 0149; internal/limits). `go_limits_tag` is the one place: empty, and the tests run on the shipped
# limits, which is where they are to go back to once they have a machine of their own. CI's `fast` job has one and
# passes `go_limits_tag=` (ADR 0153). What ships is built by
# `build` and `cross`, which name no tag, and internal/limits and scripts/ci hold both. The pin above stays until it is measured anew.
#
# `go_test_timeout` is how long `go test` lets ONE package's tests run before it ends them itself, with a panic
# that names the test still running and prints every goroutine: the one account of a hang there is. It is 15m
# here, for a developer's machine under whatever else it is doing. CI passes its own beside `go_test_p`
# (work item 400): whatever runs `make test` under a limit of its own must be ended by `go test` first, or the
# limit cancels the run and nothing is named. That happened on 2026-11-16 (run 43896319385, attempt 1): the
# `fast` job, whose limit was 11 minutes, ran this line under 15m, printed its last package 19 s in and was
# cancelled 10 min 36 s later with no test named. The job passes 10m now (5m until ADR 0043); `ci.yml` has the sum
# that keeps a job's limit above its test timeout. Like `go_test_p` it is a `:=`, so only a command line changes it.
go_limits_tag      := longlimits
go_test_flags       = -p $(go_test_p) -tags '$(go_limits_tag)' -race -shuffle=on -count=1 -timeout $(go_test_timeout)
go_test_p          := 2
go_test_timeout    := 15m
# What `test` gives the conformance suite as --limits-at-least. The protocol's own limits (a message pushed within
# 5 s, a watch gone within 5 s) judge an adapter, and on a machine that is busy with other work they judge the
# machine: so a limit here only ends a hang. CI's `fast` job passes 0s and holds the adapters to the protocol's
# numbers, on a runner of its own (ADR 0142). A `:=`, like `go_test_p`: only a command line changes it.
conformance_limits := 1m
# The same as `go_test_timeout` for server-test's Go tests. CI's `server` job passes 5m, which its sum counts with.
go_server_timeout  := 15m
go_toolchain       := go$(shell sed -n 's/^go //p' go.mod)
# Reproducible-build environment for `build` and `cross`. -trimpath, -buildvcs=false and a pinned
# GOTOOLCHAIN are NOT sufficient on their own: GOAMD64, GOARM64 and GOFLAGS are read from whatever the
# developer happens to have exported, and each of them changes the output bytes. Measured here on one
# machine, same source, same go_flags: GOAMD64=v3 moved linux/amd64 from fb4ae34d… to 7da9f338…,
# GOARM64=v9.0 moved linux/arm64 from fbfadcaf… to baf92a1e…, and GOFLAGS=-tags=foo moved linux/amd64 to
# c60d2bee…. goreleaser pins goamd64/goarm64 itself (7.7), so an unpinned `make cross` can disagree with
# the release build, with CI and with the next developer for a reason no flag in go_flags covers — which
# is exactly the cross-host claim P1-1 exists to make. Pin them at the recipe.
go_build_env       := GOTOOLCHAIN=$(go_toolchain) CGO_ENABLED=0 GOFLAGS= GOAMD64=v1 GOARM64=v8.0
golangci_lint      := $(bin_dir)/golangci-lint
golangci_version   := v2.14.0
goreleaser         := $(bin_dir)/goreleaser
goreleaser_version := v2.18.0
ld_flags            = -s -w -X github.com/appshapes/brigade/internal/buildinfo.Version=$(version)
mutant_tags        := mutant_noack mutant_teamleak mutant_trustsender mutant_caporder
ld_flags_dev        = -s -w -X github.com/appshapes/brigade/internal/buildinfo.Version=$(version)-dev
plugin_json        := plugin/.claude-plugin/plugin.json
plugin_version     := $(shell cat plugin/bin/VERSION)
sha256              = $(if $(shell command -v sha256sum),sha256sum,shasum -a 256)
supabase           ?= npx --yes supabase@2.116.0
deno               ?= npx --yes deno@2.6.2
supabase_exclude   := studio,postgres-meta,imgproxy,storage-api,edge-runtime,mailpit,logflare,vector,supavisor
tag                := $(shell git log -1 --pretty=format:"%H")
targets            := darwin/arm64 darwin/amd64 linux/amd64 linux/arm64 windows/amd64 windows/arm64   # the four D33 targets and card 133's two
# The Windows launcher (card 133, .context/plans/native-windows.md §3.1): plugin/bin/brigade.exe is COMMITTED,
# built once from cmd/brigade-launcher with the release flags and no version stamp (it reads VERSION and
# checksums.txt beside itself at run time), so it changes only when its source or the toolchain does.
# `make launcher-check` (CI) rebuilds it and diffs; `make launcher` rewrites it to commit.
launcher_src       := ./cmd/brigade-launcher
launcher_exe       := plugin/bin/brigade.exe
launcher_build      = $(go_build_env) GOOS=windows GOARCH=amd64 go build $(go_flags) -ldflags '-s -w' -o
tools_mod          := tools.mod
version            ?= $(plugin_version)

# Strip the outer Claude Code session's variables from targets that run proof scripts or launch claude:
# inherited CLAUDE_PID/CLAUDE_CODE_MESSAGING_* would make the harness ignore the scripts' BRIGADE_* values,
# refuse --sink, and leak the outer session's socket into nested `claude -p` runs (9.6).
#
# By PREFIX, never by enumeration. The plan's eight-name `env -u` list is measurably short: E0-4 found
# CLAUDE_CODE_BRIDGE_SESSION_ID missing from it and E0-7 found CLAUDE_EFFORT and AI_AGENT (which is not even
# CLAUDE-prefixed) missing too — stripping by prefix removed ELEVEN variables where the list removed eight.
# `env -u` cannot express a prefix, so the -u list is computed from make's own environment at parse time.
# CLAUDE_CONFIG_DIR is the single exception and must survive: the whole test estate depends on the config dir
# staying non-default, and it is never hardcoded anywhere.
unclaude_keep      := CLAUDE_CONFIG_DIR
unclaude_vars      := $(filter-out $(unclaude_keep),$(shell env | sed -n -e 's/^\(CLAUDE[0-9A-Za-z_]*\)=.*/\1/p' -e 's/^\(AI_AGENT[0-9A-Za-z_]*\)=.*/\1/p'))
unclaude           := env $(patsubst %,-u %,$(unclaude_vars))

# ========== Help ==========

# `make help` also answers "who calls this": a trailing ` (CI)` marks every target that a step of
# `.github/workflows/*.yml` invokes, and no other target. Adapted from thinktech-web/Makefile:139,143,147,157,
# which PREFIXES `## Jenkins-invoked: ` instead -- a prefix would push all nineteen descriptions right by its
# own width in this `%-22s` layout, and four of the nineteen already carried a trailing marker.
.PHONY: help
help: ## Show this help message
	@echo "Make commands"
	@echo ""
	@echo "Usage: make [target] [var=value ...]"
	@echo ""
	@echo "Available targets:"
	@grep -E '^[a-zA-Z0-9_-]+:.*?## .*$$' $(MAKEFILE_LIST) | sort | awk 'BEGIN {FS = ":.*?## "}; {printf "  %-22s %s\n", $$1, $$2}'

# ========== Setup ==========

.PHONY: setup
setup: ## go mod download, pinned golangci-lint and goreleaser into ./bin, dev tools, .env scaffold, docker check, push.autoSetupRemote
	go mod download
	go mod download -modfile=$(tools_mod)
	mkdir -p $(bin_dir)
	curl -sSfL https://golangci-lint.run/install.sh | sh -s -- -b $(bin_dir) $(golangci_version)
	$(MAKE) setup-goreleaser
	@command -v shellcheck >/dev/null || { [ "$$(uname -s)" = Darwin ] && brew install shellcheck || echo "install shellcheck for make plugin-check (CI enforces it)"; }
	@cp -n .env.example .env || true
	docker version >/dev/null
	git config push.autoSetupRemote true

.PHONY: setup-lint
setup-lint: ## Install only the pinned golangci-lint into ./bin (no Docker, no goreleaser) (CI)
	mkdir -p $(bin_dir)
	curl -sSfL https://golangci-lint.run/install.sh | sh -s -- -b $(bin_dir) $(golangci_version)

.PHONY: setup-goreleaser
setup-goreleaser: ## Download the pinned goreleaser release binary into ./bin (release rehearsal only)
	gh release download $(goreleaser_version) --repo goreleaser/goreleaser --pattern "goreleaser_$$(uname -s)_$$(uname -m | sed 's/aarch64/arm64/').tar.gz" --dir $(bin_dir) --clobber
	tar -xzf $(bin_dir)/goreleaser_*.tar.gz -C $(bin_dir) goreleaser && rm -f $(bin_dir)/goreleaser_*.tar.gz

# ========== Build / Test / Lint ==========

# plugin_version is $(shell cat plugin/bin/VERSION). A missing or empty file expands `version` to the empty
# string and everything downstream still SUCCEEDS: the binary reports "-dev" and `make cross` writes
# brigade__darwin_arm64, all with exit 0. Fail loudly instead -- the release path depends on this stamp.
.PHONY: version-check
version-check: ## Fail when the version stamp would be empty (missing or empty plugin/bin/VERSION)
	@test -n "$(version)" || { \
	  echo 'version is empty: plugin/bin/VERSION is missing or empty.' >&2; \
	  echo 'The binary would report "-dev" and `make cross` would emit brigade__<os>_<arch>.' >&2; \
	  echo 'Restore it (0.0.0 before the first release; `make release` writes it thereafter).' >&2; \
	  exit 1; }

.PHONY: build
build: version-check ## Build bin/brigade plus the dev-only binaries for this host with the release flags (version stamped `<version>-dev`; BRIGADE_COVER=1 adds -cover) (CI)
	$(go_build_env) go build $(go_flags) $(cover_flags) -ldflags '$(ld_flags_dev)' -o $(bin_dir)/brigade ./cmd/brigade
	$(go_build_env) go build $(go_flags) $(cover_flags) -ldflags '$(ld_flags_dev)' -o $(bin_dir)/brigade-adapter-fs ./cmd/brigade-adapter-fs
	$(go_build_env) go build $(go_flags) -ldflags '$(ld_flags_dev)' -o $(bin_dir)/brigade-fake-adapter ./cmd/brigade-fake-adapter
	$(go_build_env) go build $(go_flags) -ldflags '$(ld_flags_dev)' -o $(bin_dir)/brigade-conformance ./cmd/brigade-conformance
	$(go_build_env) go build $(go_flags) -ldflags '$(ld_flags_dev)' -o $(bin_dir)/brigade-rest-stub ./cmd/brigade-rest-stub

.PHONY: build-webhook-gateway
build-webhook-gateway: version-check ## Build bin/brigade-webhook-gateway, the self-hosted webhook gateway, with the release flags
	$(go_build_env) go build $(go_flags) -ldflags '$(ld_flags_dev)' -o $(bin_dir)/brigade-webhook-gateway ./cmd/brigade-webhook-gateway

.PHONY: clean
clean: ## Remove build artifacts and local caches
	rm -rf $(bin_dir)/brigade $(bin_dir)/brigade-adapter-fs $(bin_dir)/brigade-fake-adapter $(bin_dir)/brigade-conformance $(bin_dir)/brigade-rest-stub $(bin_dir)/brigade-webhook-gateway dist $(dist_cross) cover.out $(env_test) playwright-report test-results

.PHONY: typecheck
typecheck: ## go build ./... and go vet ./... (every package, including tests) (CI)
	go build ./...
	go vet ./...

.PHONY: fmt
fmt: ## gofmt + goimports through golangci-lint
	$(golangci_lint) fmt ./...

# The gofmt step is scoped to the root module's OWN package directories, not to `.`. Plan 7.3/7.4 write it as
# `gofmt -l .`, but that is a FILESYSTEM walk while every other tool here (go build, go vet, golangci-lint) is
# MODULE-scoped. This repo commits Go under docs/research/ and scripts/experiments/, and keeps scratch under
# .ignored/ — 19 such files, every one of them inside its OWN nested go.mod and therefore not part of this
# module. `gofmt -l .` flags all 19 and turns `make lint` red over code this module does not build. Deriving
# the list from `go list` keeps the two scopes identical and stays correct as packages are added. The guards
# matter: without them a `go list` failure or an empty package set would make the check pass having read
# nothing. It lists FILES rather than directories because `gofmt` RECURSES a directory: the moment a package
# exists at the repository root `go list` emits ".", and the check silently reverts to the whole-tree walk it
# was written to eliminate (measured -- a stray root main.go brought all 8 committed nested-module files
# back). golangci-lint's own gofmt/goimports formatters cover the same ground, so this step is
# belt-and-braces rather than the only guard. There was a THIRD such path: `out="$(gofmt -l $dirs)"` word-split the directory list on spaces, so
# on a checkout whose path contains a space gofmt was handed fragments, wrote its complaints to stderr, exited
# 2 and produced no stdout — and the recipe, which looked only at stdout, passed having formatted nothing
# (measured under `.../path with spaces/`). Reading the list line by line fixes the splitting, and checking
# gofmt's exit status makes any other gofmt failure loud instead of silent.
# golangci-lint runs for BOTH supported platforms, explicitly. Build-constrained files (`_linux_test.go`,
# `_darwin_test.go`, `//go:build linux`) are invisible to a native run on the other OS, so a finding in one
# of them is a CI-only failure the developer never sees: measured -- `internal/adapterkit/pty_linux_test.go`
# carried two gosec G103 findings through three green local gates and three red CI runs (33550171587,
# 33578789887, 33581196998) before anyone looked. GOOS steers golangci-lint's package loading exactly as it
# steers `go build`, and the darwin pass on a darwin host is the native run, so nothing is linted twice
# for a different reason than "the other platform's files".
#
# The three mutant tags are applied ONE AT A TIME, on the one package that has mutants, and never in the
# config: `.golangci.yml`'s former `run.build-tags: [all three]` excluded every `//go:build !mutant_*` twin,
# so the REAL ack, list and send implementations were never linted (measured in P1-5 with an unused function
# planted in each twin: 0 issues from the config-tagged run, 1 from each of these).
.PHONY: lint
lint: ## golangci-lint for darwin, linux AND windows (config verify + run, formatters included) and a plain gofmt check (CI)
	$(golangci_lint) config verify
	@files=$$(go list -f '{{$$d:=.Dir}}{{range .GoFiles}}{{$$d}}/{{.}}{{"\n"}}{{end}}{{range .CgoFiles}}{{$$d}}/{{.}}{{"\n"}}{{end}}{{range .TestGoFiles}}{{$$d}}/{{.}}{{"\n"}}{{end}}{{range .XTestGoFiles}}{{$$d}}/{{.}}{{"\n"}}{{end}}' ./...) || exit 1; \
	  test -n "$$files" || { echo "gofmt check: go list produced no Go files" >&2; exit 1; }; \
	  out="$$(printf '%s\n' "$$files" | while IFS= read -r f; do gofmt -l "$$f" || exit 1; done)" \
	    || { echo "gofmt check: gofmt itself failed" >&2; exit 1; }; \
	  test -z "$$out" || { echo "$$out"; exit 1; }
	GOOS=darwin $(golangci_lint) run ./...
	GOOS=linux $(golangci_lint) run ./...
	GOOS=windows $(golangci_lint) run ./...
	@for t in $(mutant_tags); do \
	  echo "$(golangci_lint) run --build-tags $$t ./internal/adapters/fs/..."; \
	  $(golangci_lint) run --build-tags $$t ./internal/adapters/fs/... || exit 1; \
	done
	@for os in darwin linux windows; do \
	  echo "GOOS=$$os $(golangci_lint) run --build-tags longlimits ./internal/limits/..."; \
	  GOOS=$$os $(golangci_lint) run --build-tags longlimits ./internal/limits/... || exit 1; \
	done

.PHONY: lint-fix
lint-fix: ## golangci-lint --fix and fmt
	$(golangci_lint) run --fix ./...
	$(golangci_lint) fmt ./...

# The third line is conformance(rest): the bundled `rest` adapter in bin/brigade against the stand-in server of
# internal/adapters/rest/stub, which answers every request of docs/backend-rest-v1.md by running the fs adapter
# in-process. brigade-rest-stub starts that server on a loopback port in a temporary directory, runs the command after
# its `--` with {url} replaced by the server's base url, and exits with the command's status; the suite's own `--`
# (the adapter's fixed arguments) is part of that command. C-58, C-59, C-60 and C-62 are left out there: the stand-in does not carry the
# contract's sections 3e and 3f, whose rules brigade-server has, and server-test runs them against that one. No Docker and no local stack, like the fs line.
.PHONY: test
test: build ## Unit + testscript + harness + conformance(fs) + conformance(rest) with -race; no Docker and no local stack (what `make commit` runs) (CI)
	go test $(go_test_flags) -covermode=atomic -coverprofile=cover.out ./...
	$(bin_dir)/brigade-conformance --limits-at-least $(conformance_limits) --shared-env BRIGADE_FS_ROOT $(cover_env) --adapter $(bin_dir)/brigade-adapter-fs
	$(bin_dir)/brigade-rest-stub -- $(bin_dir)/brigade-conformance --limits-at-least $(conformance_limits) --env BRIGADE_REST_URL={url} --skip C-58,C-59,C-60,C-62 $(cover_env) --adapter $(bin_dir)/brigade -- adapter rest

.PHONY: vuln
vuln: build ## govulncheck on the source tree and on the built binary (pinned in tools.mod) (CI)
	go tool -modfile=$(tools_mod) govulncheck ./...
	go tool -modfile=$(tools_mod) govulncheck -mode binary $(bin_dir)/brigade

.PHONY: tidy-check
tidy-check: ## Fail if go.mod/go.sum would change (CI)
	go mod tidy -diff
	go mod verify

# The `!` inverts grep's exit status, so anything that makes grep exit non-zero for a reason other than
# "no disallowed module found" passes silently: a MISSING docs/allowed-deps.txt makes grep exit 2 and the
# check would report success having read nothing. `test -s` closes that (and the empty-allowlist case).
# The grep is the subset test (nothing linked outside the allow-list); the `diff` after it is the EQUALITY
# test P2-6 promised once the shipped set was actually linked: bin/deps.txt must be byte-equal to
# docs/allowed-deps.txt (five modules), so an empty deps.txt — which the subset test alone passes vacuously —
# and a module that silently stopped being linked both fail as loudly as a module that was added. The
# allow-list is kept in `LC_ALL=C sort` order for that reason.
# The `go version -m` step writes to a file instead of piping into awk for the same reason: in a pipeline the
# recipe's exit status is the LAST command's, so a failing `go version -m` (a binary the toolchain cannot
# read) left an empty deps.txt behind and the allowlist check then passed having inspected nothing —
# measured: pipeline exit 0, deps.txt 0 bytes, check exit 0. With the redirect its status is the recipe's.
.PHONY: deps-check
deps-check: build ## Fail unless bin/brigade links exactly the modules in docs/allowed-deps.txt (subset, then equality) (CI)
	test -s docs/allowed-deps.txt
	go version -m $(bin_dir)/brigade > $(bin_dir)/buildinfo.txt
	awk '$$1 == "dep" {print $$2}' $(bin_dir)/buildinfo.txt | LC_ALL=C sort > $(bin_dir)/deps.txt
	@echo "deps-check: $$(grep -c . $(bin_dir)/deps.txt || true) linked module(s) checked against docs/allowed-deps.txt"
	! grep -vxF -f docs/allowed-deps.txt $(bin_dir)/deps.txt
	diff $(bin_dir)/deps.txt docs/allowed-deps.txt

.PHONY: schema
schema: ## Regenerate docs/protocol-v1.schema.json from the Go wire types
	go run ./cmd/brigade-schema > docs/protocol-v1.schema.json

# Neither the `test -s` nor the temp file is decoration. Piping the generator straight into `diff -` makes the
# recipe's exit status diff's alone, so (a) a generator that printed nothing while the committed file was also
# empty compared empty with empty and passed — measured, exit 0 — and (b) a generator that wrote the right
# bytes and then failed was invisible, also measured. `make schema` writes the same file this diffs, so the
# two can drift into vacuity together. The redirect makes the generator's own status the recipe's.
.PHONY: schema-check
schema-check: ## Fail if docs/protocol-v1.schema.json is stale, empty or ungenerable (CI)
	test -s docs/protocol-v1.schema.json
	mkdir -p $(bin_dir)
	go run ./cmd/brigade-schema > $(bin_dir)/schema.json
	diff $(bin_dir)/schema.json docs/protocol-v1.schema.json

# The files are listed explicitly because `supabase test db` (CLI 2.116.0, pg_prove 3.36) discovers tests
# RECURSIVELY under supabase/tests, so the bare form runs supabase/tests/helpers/auth.sql — the `\ir`-included
# fixture helper of plan 9.3, which has no plan line — as a test and fails the run with "No plan found in TAP
# output" while every real assertion passes (measured in P2-4). An explicit list is not recursed.
.PHONY: test-db
test-db: ## pgTAP tests in supabase/tests against the running local stack (CI)
	$(supabase) test db supabase/tests/*.sql

# Two halves, each a target of its own, because CI runs them in two jobs on two stacks (card 245): the adapter's
# live tests take 139 s and conformance(supabase) 77 s on CI's runner (run 42871717045), and the first half's
# fault tests stop the realtime container and restart the whole stack, which nothing else may share. `make
# test-integration` still runs both against the one local stack, as two recipe lines and not as two
# prerequisites: `make -j` starts prerequisites together, and the stack would restart under the conformance suite.
.PHONY: test-integration
test-integration: ## Adapter integration, the webhook gateway + conformance(supabase) against the local stack (reads $(env_test))
	$(MAKE) test-integration-adapter
	$(MAKE) test-integration-gateway
	$(MAKE) test-integration-functions
	$(MAKE) test-integration-conformance

# No `build` prerequisite: these tests run the adapter in process, and the only things they spawn are `docker`
# and `make supabase-stop`/`supabase-start` (the fault tests).
.PHONY: test-integration-adapter
test-integration-adapter: ## The Supabase adapter's live tests, the fault tests included, against the local stack (reads $(env_test)) (CI)
	set -a; . ./$(env_test); set +a; BRIGADE_TEST_LIVE=1 BRIGADE_TEST_DOCKER=1 go test -count=1 -tags '$(go_limits_tag)' -timeout 20m -run 'Integration|Supabase' ./internal/adapters/supabase/...

# The webhook gateway for a team on the stack (work items 389 and 408): the built `brigade` and
# `brigade-webhook-gateway` as real processes, the gateway its own host for the bundled `supabase` adapter. It is
# the one live test outside the adapter's package, so it is a target of its own, and it runs after the adapter's
# tests and never beside them: their fault tests restart the stack. No `build` prerequisite: the test builds what
# it runs. Without BRIGADE_TEST_DOCKER: it stops nothing. With -v, so that the log of the job says what a bare
# `ok` does not: that the test ran and was not skipped, and what the gateway answered on the stack.
.PHONY: test-integration-gateway
test-integration-gateway: ## The webhook gateway for a team on the local stack, through the built binaries (reads $(env_test)) (CI)
	set -a; . ./$(env_test); set +a; BRIGADE_TEST_LIVE=1 go test -count=1 -tags '$(go_limits_tag)' -timeout 5m -v -run '^TestTheWebhookGatewayOnSupabaseThroughTheRealBinary$$' ./internal/harness/e2e/

# The mail and Slack gateways' inbound Edge Functions on the local stack (work item 388): mail-in and slack-in as
# they are served, run by Deno against the stack's database, with a stand-in for the connector and for Slack's API
# (supabase/functions/_live/). `make functions-check` type-checks that directory and runs none of it: it has no
# stack. It runs after the adapter's tests and never beside them, as the gateway's test above.
.PHONY: test-integration-functions
test-integration-functions: ## The mail and Slack gateways' inbound functions against the local stack's database (reads $(env_test)) (CI)
	set -a; . ./$(env_test); set +a; cd supabase/functions && $(deno) task test-live

# No --setup on the conformance line: with the BRIGADE_SUPABASE_* pair in the environment, `team create`/`team join`
# bind an empty profile themselves (4.1's rule for a human shell, and the suite is one), so the suite provisions its
# own teams, learns the join secret and runs C-28/C-40 instead of skipping them; scripts/ci/conformance-setup-supabase.sh
# stays as the documented out-of-band alternative for a backend whose principals are provisioned elsewhere.
.PHONY: test-integration-conformance
test-integration-conformance: build ## conformance(supabase) with --slow against the local stack (reads $(env_test)) (CI)
	set -a; . ./$(env_test); set +a; $(bin_dir)/brigade-conformance --slow --env BRIGADE_SUPABASE_URL=$$SUPABASE_URL --env BRIGADE_SUPABASE_PUBLISHABLE_KEY=$$SUPABASE_PUBLISHABLE_KEY $(cover_env) --adapter $(bin_dir)/brigade -- adapter supabase

.PHONY: test-all
test-all: test test-db advisor-lints test-integration e2e ## Everything (requires `make supabase-start supabase-env`)

.PHONY: conformance
conformance: build ## Run the conformance suite against an adapter (usage: make conformance adapter=<executable> [args="-- fixed args"])
	$(bin_dir)/brigade-conformance --adapter $(adapter) $(args)

# The Brigade server (work item 89, .context/plans/brigade-server.md): the Rust workspace under server/. It shares
# no code with the Go side, has its own version (server/VERSION) and its own dependency list (server/deny.toml), and
# it is OUTSIDE the acceptance gate: `make test` and `make push` run no Rust, and none of the targets below is a
# prerequisite of anything above. What joins the two sides is the contract (docs/backend-rest-v1.md) and the
# conformance suite run through the bundled `rest` adapter, which is why server-test builds the Go binaries first.
# Every recipe runs inside server/, because rustup reads the toolchain pin (server/rust-toolchain.toml) from the
# working directory and not from --manifest-path.
.PHONY: server-build
server-build: ## Build server/target/release/brigade-server, the Brigade server (Rust; needs cargo, outside the acceptance gate)
	cd server && cargo build --release --locked

.PHONY: server-check
server-check: ## rustfmt and clippy on server/ with warnings denied, with and without the Cavalry feed (CI)
	cd server && cargo fmt --all --check
	cd server && cargo clippy --workspace --all-targets --locked -- -D warnings
	cd server && cargo clippy --workspace --all-targets --locked --no-default-features -- -D warnings

# The board's app (server/app) is built when it changes, and what is built is committed: the server has it in its
# binary, and building the server needs no Node. `BROWSERS` names the browsers that a test opens, and is all three when
# it is empty; CI has Chromium alone.
app_packages := server/app/node_modules/.package-lock.json
$(app_packages): server/app/package-lock.json
	cd server/app && npm ci --ignore-scripts
	touch $@

.PHONY: server-app
server-app: $(app_packages) ## Build the board's app into server/app/built, which the server has in its binary, and commit it (needs Node 24)
	cd server/app && node build.ts

.PHONY: server-app-check
server-app-check: $(app_packages) ## The types of the board's app, and server/app/built rebuilt from its sources and compared (needs Node 24) (CI)
	cd server/app && npm run check
	cd server/app && node build.ts --check

.PHONY: server-app-test
server-app-test: $(app_packages) ## The tests of the board's app on its stand-in server, in browsers with no window (BROWSERS=chromium for that one alone; needs Node 24 and Playwright's browsers) (CI)
	cd server/app && BROWSERS='$(BROWSERS)' BRIGADE_SERVER= npm test

# CI's letters are wider than a Mac's (work item 776). FILES may also carry a flag of the test runner's; one with a space goes to the script itself.
.PHONY: server-app-test-linux
server-app-test-linux: ## The same tests with the letters that CI has, in a Linux container: before a push that changes how the app is laid out (FILES=test/app.test.ts for one file; BROWSERS as above, Chromium alone when it is not given; needs Docker)
	BROWSERS='$(BROWSERS)' scripts/app-test-linux.sh $(FILES)

.PHONY: server-app-e2e
server-app-e2e: $(app_packages) ## The board's app on the built server, in browsers with no window: a link, a sign-in with a stand-in provider, a board that follows what members change, and somebody the owner removes (BROWSERS=chromium for that one alone; needs cargo, Node 24 and Playwright's browsers) (CI)
	cd server && cargo build --locked -p brigade-server
	cd server/app && BROWSERS='$(BROWSERS)' BRIGADE_SERVER=$(CURDIR)/server/target/debug/brigade-server node --test --test-timeout=120000 test/server.test.ts

# The second line runs the tests marked ignored: the conformance suite through bin/brigade's rest adapter against a
# running server, on the file log and then with --slow on the Cavalry feed (the contract's section 6), and a take-in
# by bin/brigade's rest adapter whose answer is lost on the way back and that owns the team when it is run again
# (work item 328). One at a
# time, so the suite's own deadlines are met on a runner with four cores. The third is the member's side against
# the same server: the built `brigade` creates a team with --adapter rest, a second member joins, and a message is
# delivered, over TLS with a certificate that only its pin in the team file makes trusted. `make test` runs that
# test too, against the stand-in server; BRIGADE_E2E_SERVER is what points it at the real one. With it go the two
# tests of a team that moves to the server, which need the server's own import and its move ticket and so run here
# only: the operator takes the team in and each member's machine joins once with the secret it has; (work item
# 273) the administrator records the move on the backend the team leaves, and a member's next session follows;
# (work item 327) the sessions that are running at the time follow at their next prompts, and a member's several
# checkouts follow at once with one join, each session staying its own checkout's; and the last ten
# (work item 328) are the move by one command, `brigade team move --to`, which `make test` runs against the
# stand-in server too: the move and its refusals, the command stopped at each step and run again, the move
# made from inside a session, a take-in whose answer is lost and the same command run again, the sessions
# that are running when the command is run from one of them, a record that exists and is not cleared by a
# second run or a second move, the command killed in the middle of a step, a finished move run again and
# stopped, a server that asks for a creation token, and a member who did not create the team. The last thirty-four
# are work item 341's. Thirty-three are a team's move from one server to another, each on two built servers
# over TLS, and one, named at the end of this comment, leaves the filesystem backend for a built server. `make test`
# runs all but the fifth against two stand-in servers too: the move by its owner with a member's next session
# following at its start, the sessions that are running following at their next prompts, a team that comes
# back to a server it left, whose record of the leaving is cleared before the other server records anything,
# and a member who missed one move and does not follow the next. The fifth needs the server's data directory
# and so runs here only: a server started from a copy of it is no place to move a team to. The six after it:
# a team ended on the server it left by naming that server (`--on`), a member revoked on the server a team
# returns to, who follows with the ticket as who he was, the older road back to a server (`--ticket-file`)
# clearing that server's record of the leaving, two servers that name each other sending no session anywhere,
# the same command run again after an earlier move, and the server a team is on, under another address, being
# no place to move it to. The next five: a member put out of the server the team moved to, who comes back by
# the ticket when revoked and stays out when banned, the team's owner answered `unauthorized` once and owning
# the team still, an earlier server under another address known for what it is, the same command choosing no
# backend while one it left does not answer, and a server that does not answer told as that and not as a team
# file that does not match. The next three: a server that answers a refusal told as one, with the join that
# helps; a rejoin that is refused asked for once, so that the member's own join is still heard; and a member
# whose ban was lifted let in again once the refusal is fifteen minutes old. The last two: a record alone not
# choosing the backend a command that is run again leaves, and what a session was told of two servers that
# name each other kept for its prompts and taken back by its member's own join. The four after them: a member
# who never was on the server the team moved to, whose first join that server did not answer, told that it did
# not answer and not that the team file does not match; a session's start whose own follow could not ask,
# saying that the team file does not match and leaving what was left; what a follow left of two servers that name each other taken
# back by a running session's prompt once the file names the server the session is on again; and the same
# command run again in a checkout left behind on an earlier server, choosing no backend where two record the
# move. And of the round after: a member revoked on the server he joined, over what an earlier follow left,
# told to join and not to wait; what a follow left that is still true, left there by a session that runs
# on the server the file names in a checkout pinned elsewhere; the commands a move prints, run as printed
# where one host carries three servers of the team; a member who does not own the team, told that its
# owner clears the record; the older form, which does not tell a member who cannot record to run it again;
# a server that says to wait, told as one that did not answer wherever a follow asks it anything; what a
# follow left, said by a prompt however long ago it was left; and the same
# command run again while the server the team is leaving refuses to say what it records, which chooses nothing
# and says that the server refuses. One
# more of that work item, the one before the last in the list, leaves the filesystem backend for a built
# server: an adapter that cannot say what it offers counts as a backend that did not answer, and takes back
# nothing an earlier follow left.
#
# The last test of the list is work item 389's: the built webhook gateway, which is its own host for the adapter
# and carried the Supabase adapter alone, registered on the server, a session's message POSTed to its target, and
# a signed request delivered to a session.
#
# `TestTheBoardsRequests` asks the server the list of questions about a team's board (the contract's section 3d) that
# `make test` asks the stand-in server (work item 583).
#
# The last two lines hold the server's copy of the board's rules to the Go one by 1,500 random boards (work item 582,
# ADR 0055): the tool prints the seed they are made from.
#
# The `go test` lines carry a `-timeout` that CI's `server` job sets to 5m (work item 400): the first one's package takes
# about 24 s on CI's runner, and a hang has to be ended by `go test`, which names it, and not by the job, which names
# nothing. The job passes `conformance_limits=0s` too: there the suite holds the server to the protocol's own limits.
# Every cargo test below names the workspace: with one package named, cargo builds what it leans on a second time with
# other features, 31 s on CI's runner (work item 741).
.PHONY: server-test
server-test: build ## The server's tests, conformance(server) through the rest adapter (file log, then --slow on the Cavalry feed), a team created, joined and used on the server over TLS, a team moved there with its join secret, its members following it there with no command, a team moved there by one command, a team moved from one server to another, a team's board pushed, read, moved with its people and opened in a browser by a link and a stand-in provider, and the board's rules held to the Go ones by 1,500 random boards, whose seed it prints (CI)
	cd server && cargo test --workspace --locked
	cd server && BRIGADE_BIN_DIR=$(CURDIR)/$(bin_dir) BRIGADE_CONFORMANCE_LIMITS=$(conformance_limits) cargo test --workspace --locked --test server -- --ignored --test-threads=1
	BRIGADE_E2E_SERVER=$(CURDIR)/server/target/debug/brigade-server go test -count=1 -tags '$(go_limits_tag)' -timeout $(go_server_timeout) -run '^(TestATeamOnAServerThroughTheRealBinary|TestATeamMovesToAServerWithItsSecretThroughTheRealBinary|TestATeamsMembersFollowItToAServerThroughTheRealBinary|TestRunningSessionsFollowTheirTeamToAServerThroughTheRealBinary|TestAMoveAcrossAMembersCheckoutsThroughTheRealBinary|TestATeamMovesToAServerByOneCommandThroughTheRealBinary|TestAMoveStoppedAtEachStepEndsTheSameWhenRunAgainThroughTheRealBinary|TestATeamIsMovedFromInsideASessionThroughTheRealBinary|TestATakeInWhoseAnswerIsLostKeepsItsProfileThroughTheRealBinary|TestRunningSessionsFollowAMoveMadeByOneCommandThroughTheRealBinary|TestARecordThatExistsIsNotClearedByAMoveThroughTheRealBinary|TestAMoveKilledInTheMiddleOfAStepIsFinishedByTheSameCommandThroughTheRealBinary|TestAFinishedMoveRunAgainAndStoppedIsMendedByTheSameCommandThroughTheRealBinary|TestATeamMovesToAServerThatAsksForACreationTokenThroughTheRealBinary|TestAMemberWhoDidNotCreateTheTeamIsRefusedBeforeAServerIsAskedThroughTheRealBinary|TestATeamMovesFromOneServerToAnotherByOneCommandThroughTheRealBinary|TestRunningSessionsFollowAMoveFromOneServerToAnotherThroughTheRealBinary|TestATeamThatComesBackToAServerClearsTheRecordOfItsLeavingThroughTheRealBinary|TestAMemberWhoMissedAMoveDoesNotFollowTheNextThroughTheRealBinary|TestAServerStartedFromACopyOfTheDataIsNoPlaceToMoveATeamToThroughTheRealBinary|TestATeamIsEndedOnTheServerItLeftByNamingThatServerThroughTheRealBinary|TestAMemberRevokedOnTheServerATeamReturnsToFollowsWithTheTicketThroughTheRealBinary|TestTheOlderRoadBackToAServerClearsItsRecordOfTheLeavingThroughTheRealBinary|TestTwoServersThatNameEachOtherSendNoSessionAnywhereThroughTheRealBinary|TestTheSameCommandRunAgainAfterAnEarlierMoveFindsTheBackendItLeavesThroughTheRealBinary|TestTheServerATeamIsOnUnderAnotherAddressIsNoPlaceToMoveItToThroughTheRealBinary|TestAMemberPutOutOfTheServerTheTeamMovedToComesBackOrStaysOutAsTheServerSaysThroughTheRealBinary|TestTheOwnerAnsweredUnauthorizedOnceStillOwnsTheTeamThroughTheRealBinary|TestAnEarlierServerUnderAnotherAddressIsKnownForWhatItIsThroughTheRealBinary|TestARerunDoesNotGuessWhileABackendTheTeamWasOnDoesNotAnswerThroughTheRealBinary|TestAServerThatDoesNotAnswerIsNotToldAsATeamFileThatDoesNotMatchThroughTheRealBinary|TestAFirstJoinTheServerDidNotAnswerIsNotToldAsATeamFileThatDoesNotMatchThroughTheRealBinary|TestAStartThatCouldNotAskSaysThatTheFileDoesNotMatchThroughTheRealBinary|TestAMemberRevokedOnTheServerHeJoinedIsNotToldToWaitThroughTheRealBinary|TestAServerThatRefusesIsNotToldAsOneThatDidNotAnswerThroughTheRealBinary|TestARefusedRejoinIsAskedForOnceAndLeavesTheMembersOwnJoinToHimThroughTheRealBinary|TestALiftedBanBringsTheMemberBackWhenTheRefusalIsFifteenMinutesOldThroughTheRealBinary|TestARecordAloneDoesNotChooseTheBackendARerunLeavesThroughTheRealBinary|TestARerunDoesNotTakeTheCheckoutsBackendWhereAnotherRecordsTheMoveTooThroughTheRealBinary|TestWhatASessionWasToldOfTwoServersThatNameEachOtherIsKeptAndTakenBackThroughTheRealBinary|TestWhatARunningSessionWasToldOfTwoServersIsTakenBackWhenTheFileGoesBackThroughTheRealBinary|TestARunningSessionLeavesWhatAFollowLeftThatIsStillTrueThroughTheRealBinary|TestTheCommandsAMovePrintsRunAsPrintedWhereOneHostCarriesTheTeamsServersThroughTheRealBinary|TestAMemberWhoDoesNotOwnTheTeamIsToldThatItsOwnerClearsTheRecordThroughTheRealBinary|TestTheOlderFormDoesNotTellAMemberWhoCannotRecordToRunItAgainThroughTheRealBinary|TestAServerThatSaysToWaitIsNotToldAsOneThatRefusesThroughTheRealBinary|TestAPromptSaysWhatTheLastFollowLeftHoweverLongAgoThroughTheRealBinary|TestAnAdapterThatCannotDescribeItselfTakesNothingBackThroughTheRealBinary|TestARerunDoesNotLeaveOutAServerThatRefusesTheReadThroughTheRealBinary|TestTheWebhookGatewayOnAServerThroughTheRealBinary)$$' ./internal/harness/e2e/
	BRIGADE_E2E_SERVER=$(CURDIR)/server/target/debug/brigade-server go test -count=1 -tags '$(go_limits_tag)' -timeout $(go_server_timeout) -run '^(TestATeamThatMovesHasItsBoardOnTheServer|TestThePeopleOfABoardThroughTheRealBinary|TestWhoOpensABoardInABrowserThroughTheRealBinary|TestFilesOfTheBuiltServer|TestAMovedTeamsFilesComeWithIt|TestPeopleKeepTheirIdsWhenTheirTeamMovesThroughTheRealBinary|TestATeamWithTwoOwnersThroughTheRealBinary|TestAProjectOnTwoMachinesThroughTheRealBinary|TestWorkFromAnotherToolReachesBothMachines)$$' ./internal/harness/e2e/
	BRIGADE_E2E_SERVER=$(CURDIR)/server/target/debug/brigade-server go test -count=1 -tags '$(go_limits_tag)' -timeout $(go_server_timeout) -run '^TestTheBoardsRequests$$' ./internal/adapters/rest/stub/
	go run ./cmd/brigade-board-cases random server/target/random-boards.ndjson
	cd server && BRIGADE_BOARD_CASES=$(CURDIR)/server/target/random-boards.ndjson cargo test --workspace --locked --test cases -- --ignored

# A customer's server and its members' plugins are updated at different times (work item 741). Each target runs the
# end-to-end tests of server-test with one side of this tree and the other of a release, which it asks GitHub for
# (`gh`). CI's `server` job runs all three; no other target depends on them, because they need the network.
.PHONY: versions-apart-plugin
versions-apart-plugin: build ## This tree's plugin on the last released server, which is downloaded and checked: the end-to-end tests of server-test that a server of that version can pass; then that server on the data this tree's leaves (needs gh and cargo) (CI)
	scripts/ci/versions-apart.sh plugin

# The oldest server that later plugins are promised to work with (the owner's ruling of 2026-12-29, ADR 0112): it moves
# on his word alone, and docs/project-owner/server/keep-the-server.md names it.
oldest_server := 0.11.1
.PHONY: versions-apart-oldest
versions-apart-oldest: build ## This tree's plugin on the oldest server it is promised to work with, downloaded and checked: the same tests without those that ask for what came later (needs gh) (CI)
	scripts/ci/versions-apart.sh plugin server-v$(oldest_server)

.PHONY: versions-apart-server
versions-apart-server: ## The last released plugin on this tree's server: its own end-to-end tests, from its tag (needs gh and cargo) (CI)
	cd server && cargo test --workspace --locked --no-run
	scripts/ci/versions-apart.sh server server/target/debug/brigade-server

# The move from the backend it was built for (work items 273 and 328): two of server-test's tests with a team on
# the local Supabase stack as the team that moves, by the record and the operator's ticket, and by the one command.
# It needs the stack up with its migrations applied (`make supabase-start supabase-env`) and builds the server, so
# it is a target of its own and no other target, and no CI job, depends on it: CI's `supabase` job builds no
# server and its `server` job starts no stack.
.PHONY: test-move-live
test-move-live: build ## A team moved from the local Supabase stack to the built server, by the record and by the one command, and its members following it with no command of theirs (needs `make supabase-start supabase-env` and cargo)
	cd server && cargo build --locked -p brigade-server
	set -a; . ./$(env_test); set +a; BRIGADE_TEST_LIVE=1 BRIGADE_E2E_SERVER=$(CURDIR)/server/target/debug/brigade-server go test -count=1 -tags '$(go_limits_tag)' -run '^(TestATeamsMembersFollowItFromSupabaseToAServerThroughTheRealBinary|TestATeamMovesFromSupabaseToAServerByOneCommandThroughTheRealBinary)$$' ./internal/harness/e2e/

.PHONY: server-deps-check
server-deps-check: ## Fail unless the server links only the crates, licences and sources server/deny.toml allows, with no known advisory (needs cargo-deny) (CI)
	cd server && cargo deny --locked check

.PHONY: e2e
e2e: build ## Phase 4 no-LLM proof in watcher sink mode against the local stack (CI)
	$(unclaude) scripts/proof.sh

.PHONY: proof
proof: e2e ## The no-LLM proof, then the live proof: a message wakes an idle Claude Code session, which replies (needs a logged-in claude and tmux)
	$(unclaude) scripts/proof-live.sh

.PHONY: harness-smoke
harness-smoke: build ## Headless claude -p smoke test with the fs adapter (needs a logged-in claude; mode=bypassPermissions is card 50's arm, which writes crossSessionInbound accept into your user settings.json)
	$(unclaude) SMOKE_PERMISSION_MODE=$(mode) scripts/harness-smoke.sh

.PHONY: advisor-lints
advisor-lints: ## Security Advisor lint mirrors, run with the psql inside the local database container (no host psql needed) (CI)
	docker exec -i supabase_db_brigade psql -U postgres -d postgres -v ON_ERROR_STOP=1 < scripts/ci/advisor-lints.sql

# ========== Plugin ==========

# The five package checks are names over one check (work item 382): internal/packagecheck, run by
# cmd/brigade-packages for the harness's id in docs/harnesses.json. They were four shell scripts under scripts/ci/.
# `go run ./cmd/brigade-packages check` with no id holds every package the registry lists.
.PHONY: plugin-check
plugin-check: ## Static checks of plugin/: exec-form hooks, no .mcp.json, VERSION == plugin.json, shellcheck, no secrets, the marketplace file's pin to a release (CI)
	go run ./cmd/brigade-packages check claude-code
	scripts/ci/no-secrets.sh

.PHONY: muse-plugin-check
muse-plugin-check: ## Static checks of muse/brigade/, the Muse Code package (card 88): allowlist, native manifest, one wrapper per hook, assets equal to plugin/bin's, the marketplace catalog and its digest (CI)
	go run ./cmd/brigade-packages check muse-code
	go run ./cmd/brigade-muse-digest check

.PHONY: muse-digest
muse-digest: ## Rewrite marketplace.json's digest and version from muse/brigade/ (cards 115, 114; no Muse needed): after any change under muse/brigade/, and by make release
	go run ./cmd/brigade-muse-digest write

.PHONY: codex-plugin-check
codex-plugin-check: ## Static checks of codex/brigade/, the Codex CLI package (card 107): allowlist, native manifest, the three hook commands, the marketplace file, assets equal to plugin/bin's (CI)
	go run ./cmd/brigade-packages check codex

.PHONY: docs-check
docs-check: ## The documentation gate (cards 110, 112; work item 309): README and persona shapes, links and anchors, orphans, harness pages, options, the generated make-target and command pages, a page for every command, the changelog section, the ADRs and that a landed one keeps its text (CI)
	go run ./cmd/brigade-docs check

.PHONY: grok-plugin-check
grok-plugin-check: ## Validate Grok native package, four hooks, nineteen skills and canonical release assets (CI)
	go run ./cmd/brigade-packages check grok

.PHONY: antigravity-plugin-check
antigravity-plugin-check: ## Validate the Antigravity CLI package, its three hooks, nineteen skills and canonical release assets (CI)
	go run ./cmd/brigade-packages check antigravity

.PHONY: skills-generate
skills-generate: ## Write the five packages' skills from their one source each, skills/<name>.md (work item 393, ADR 0024): after any change to a source; then `make muse-digest`
	go run ./cmd/brigade-skills write

.PHONY: skills-check
skills-check: ## Fail when a package's copy of a skill is not what its source under skills/ renders: a copy is generated, never edited (CI)
	go run ./cmd/brigade-skills check

.PHONY: brand
brand: ## Write every file of the logo in brand/ from its seven masters, brand/masters (work item 621): after any change to a master or to internal/brandset
	go run ./cmd/brigade-brand write

.PHONY: brand-check
brand-check: ## Fail when a file of the logo in brand/ is not what its masters make: a picture is made, never edited (make test runs the same check)
	go run ./cmd/brigade-brand check

.PHONY: board-cases
board-cases: ## Answer the test boards and the test acts of internal/harness/workitem/testdata again from the Go rules and commands, and write the Unicode tables of server/crates/brigade-board (work items 582 and 588, ADRs 0055 and 0066): after any change to the board's rules, or to what `brigade work-item` and `brigade roadmap` write or refuse; then change the crate until its tests pass
	go run ./cmd/brigade-board-cases write
	BRIGADE_BOARD_ACTS=write go test -count=1 -tags '$(go_limits_tag)' -run '^TestTheAppsActsAreTheCommands$$' ./internal/harness/commands/

.PHONY: docs-generate
docs-generate: ## Regenerate docs/developer/reference/make-targets.md from this Makefile's help lines and commands.md from internal/cli's command table (docs-check fails when either is stale)
	go run ./cmd/brigade-docs generate

.PHONY: plugin-validate
plugin-validate: ## claude plugin validate on the marketplace and the plugin root
	claude plugin validate .
	claude plugin validate ./plugin --strict

.PHONY: plugin-dev-pointer
plugin-dev-pointer: build ## Write the dev-binary pointer (honours XDG_CONFIG_HOME) without launching anything; a prerequisite of plugin-dev and the manual step of docs/experiments/E3-interactive.md
	mkdir -p "$${XDG_CONFIG_HOME:-$$HOME/.config}/brigade"
	echo "$(CURDIR)/$(bin_dir)/brigade" > "$${XDG_CONFIG_HOME:-$$HOME/.config}/brigade/dev-binary"

# The `options` object `plugin-dev` puts in --settings, assembled from its two parameters. Either may be empty,
# and a comma appears only between two present halves.
#   adapter=fs      the D36 per-session OVERRIDE: adapter_command = the absolute bin/brigade-adapter-fs as a
#                   JSON array. The fs adapter's default root is the harness-computed BRIGADE_STATE_DIR's
#                   fs-adapter subdirectory, so neither --root nor BRIGADE_FS_ROOT is needed (and
#                   BRIGADE_FS_ROOT would not arrive anyway: the harness builds every adapter child's
#                   environment from scratch).
#   config_dir=<d>  the `config_dir` option (the two-personas-on-one-machine dev shape, P7-7: each persona
#                   is its own credential store; the profile option is gone).
comma := ,
plugin_dev_adapter_opt = $(if $(filter fs,$(adapter)),"adapter_command":"[\"$(CURDIR)/$(bin_dir)/brigade-adapter-fs\"]")
plugin_dev_profile_opt = $(if $(config_dir),"config_dir":"$(config_dir)")
plugin_dev_opts = $(plugin_dev_adapter_opt)$(if $(and $(plugin_dev_adapter_opt),$(plugin_dev_profile_opt)),$(comma))$(plugin_dev_profile_opt)
# mode=<default|acceptEdits|plan|auto|dontAsk|bypassPermissions> passes --permission-mode. An account that opted into
# Claude Code's auto-mode default offer starts a plain `claude` in `auto`, where no permission prompt or Skill dialog
# ever appears -- so the P3-8 checks that measure prompts (E3-interactive.md) launch with mode=default explicitly.
plugin_dev_mode = $(if $(mode),--permission-mode $(mode))

.PHONY: plugin-dev
plugin-dev: plugin-dev-pointer ## Start Claude Code with the local plugin (usage: make plugin-dev [adapter=fs] [config_dir=<dir>] [mode=default])
# ONCE per machine, in your own terminal (inside a session works too since P7-11 — `team join --secret-file` —
# but `make plugin-dev` itself runs outside one), before the first `make plugin-dev adapter=fs`. Register the fs adapter by NAME in adapters.json, then create
# the team IN YOUR PROJECT CHECKOUT — `team create` writes `.brigade.json`, the binding and the pin, and every
# later session in that checkout attaches by itself (`adapter=fs` stays useful as the per-session override):
#
#   make build
#   printf '{"fs": ["%s/bin/brigade-adapter-fs"]}\n' "$PWD" > ~/.config/brigade/adapters.json && chmod 600 ~/.config/brigade/adapters.json
#   bin/brigade team create --adapter fs --url http://127.0.0.1:1 --key placeholder --name ops --label dev --secret-file ~/brigade-ops.secret
#
# A SECOND persona on the same machine (`make plugin-dev config_dir=$HOME/.config/brigade-bob`) joins that team
# into ITS OWN store. The join secret goes from the 0600 file into the request document on stdin, never argv:
#
#   printf '{"fs": ["%s/bin/brigade-adapter-fs"]}\n' "$PWD" > $HOME/.config/brigade-bob/adapters.json && chmod 600 $HOME/.config/brigade-bob/adapters.json
#   { printf '{"human_label":"bob","join_secret":"'; tr -d '\n' < ~/brigade-ops.secret; printf '"}'; } | \
#     BRIGADE_CONFIG_DIR=$HOME/.config/brigade-bob bin/brigade team join --adapter fs
#
# (In the project checkout, `bin/brigade team join` at a TTY is the interactive form: the consent gate, then the
# secret read without echo.) Check what a team resolves to with `bin/brigade team status` in the checkout.
ifeq ($(plugin_dev_opts),)
	$(unclaude) claude $(plugin_dev_mode) --plugin-dir ./plugin
else
	$(unclaude) claude $(plugin_dev_mode) --plugin-dir ./plugin --settings '{"pluginConfigs":{"brigade@inline":{"options":{$(plugin_dev_opts)}}}}'
endif

.PHONY: plugin-dev-off
plugin-dev-off: ## Remove the local-build pointer so the bootstrap uses the pinned release again
	rm -f "$${XDG_CONFIG_HOME:-$$HOME/.config}/brigade/dev-binary"

# ========== Release ==========

.PHONY: print-version
print-version: ## Print the version pinned in plugin/bin/VERSION
	@echo $(plugin_version)

.PHONY: cross
cross: version-check ## Build dist-cross/brigade_$(version)_<os>_<arch> for every target with the exact release flags, plus checksums.txt (CI)
	rm -rf $(dist_cross) && mkdir -p $(dist_cross)
	for t in $(targets); do \
	  ext=; case $$t in windows/*) ext=.exe ;; esac; \
	  $(go_build_env) GOOS=$${t%/*} GOARCH=$${t#*/} go build $(go_flags) -ldflags '$(ld_flags)' \
	    -o $(dist_cross)/brigade_$(version)_$${t%/*}_$${t#*/}$$ext ./cmd/brigade || exit 1; \
	done
	cd $(dist_cross) && $(sha256) brigade_* > checksums.txt

.PHONY: checksums-check
checksums-check: cross ## Fail if plugin/bin/{VERSION,checksums.txt} disagree with plugin.json, a fresh build, or the published release (CI)
	scripts/ci/checksums-check.sh $(dist_cross)/checksums.txt

.PHONY: launcher
launcher: ## Rebuild plugin/bin/brigade.exe, the committed Windows launcher, with the release flags (commit it when cmd/brigade-launcher, the toolchain or golang.org/x/sys changes)
	$(launcher_build) $(launcher_exe) $(launcher_src)

.PHONY: launcher-check
launcher-check: ## Fail unless a fresh build of cmd/brigade-launcher reproduces the committed plugin/bin/brigade.exe byte for byte (CI)
	@tmp=$$(mktemp -t brigade-launcher.XXXXXX) || exit 1; \
	  $(launcher_build) "$$tmp" $(launcher_src) || { rm -f "$$tmp"; exit 1; }; \
	  if cmp -s "$$tmp" $(launcher_exe); then \
	    rm -f "$$tmp"; echo "launcher-check: $(launcher_exe) reproduces from $(launcher_src) ($$(wc -c < $(launcher_exe) | tr -d ' ') bytes)"; \
	  else \
	    rm -f "$$tmp"; echo "launcher-check: $(launcher_exe) does not reproduce from $(launcher_src) under $(go_toolchain): run 'make launcher' and commit the result" >&2; exit 1; \
	  fi

.PHONY: release
release: ## Release Brigade $(version), the plugin, the server and its app under one number: pin them to it, commit through the push chain as `$(work_item): Release $(version)`, have GitHub build all of it, tag v$(version) and push the tag, whose workflow publishes them together (usage: make release version=0.1.0 work_item=<n> [branch=<throwaway>] — work_item is the number of the release's work item on the team's Brigade Board, card=<n> still means the same, branch only for the P2-12 rehearsal; it waits for ci.yml's run on the commit it starts from and on the release commit and stops over a red or missing one, which release_over_ci=<run id|missing:sha> overrides on the owner's word)
	@test -n "$(version)" && test -n "$(work_item)$(card)" || { echo "usage: make release version=X.Y.Z work_item=<n> [branch=<name>]   (card=<n> still means work_item=<n>)"; exit 1; }
	release_over_ci='$(release_over_ci)' work_item='$(work_item)' card='$(card)' scripts/release-prep.sh $(version) $(branch)

.PHONY: release-pin
release-pin: ## Point the Claude Code, Codex CLI and Grok Build packages at the published release v$(version) with one commit through the push chain: the last step of `make release`, run by itself after a release that stopped before it (usage: make release-pin version=0.60.0 work_item=<n>; work items 424 and 543)
	@test -n "$(version)" && test -n "$(work_item)" || { echo "usage: make release-pin version=X.Y.Z work_item=<n>"; exit 1; }
	work_item='$(work_item)' scripts/release-pin.sh $(version)

.PHONY: release-dry-run
release-dry-run: ## goreleaser check + a local release without publishing (needs a clean tree and a tag on HEAD)
	$(goreleaser) check
	GOTOOLCHAIN=$(go_toolchain) $(goreleaser) release --skip=publish --clean

# The pictures of the release-notes email (docs/email/README.md). A picture is a hand-made terminal capture of
# one change, named <version>-<slug>.png, 1040 px wide, named by a line in the change's CHANGELOG entry; nothing
# reads it before it is sent, so look at it before committing it. macOS only: screencapture and sips.
.PHONY: email-picture
email-picture: ## Capture one picture for the release-notes email into docs/email/$(version)-$(slug).png, 1040 px wide, then print the CHANGELOG line to add (usage: make email-picture version=0.28.0 slug=mail-summary; drag a rectangle)
	@test -n "$(version)" && test -n "$(slug)" || { echo "usage: make email-picture version=X.Y.Z slug=<lower-case-and-dashes>" >&2; exit 2; }
	@mkdir -p docs/email
	screencapture -i -t png docs/email/$(version)-$(slug).png
	sips --resampleWidth 1040 docs/email/$(version)-$(slug).png >/dev/null
	@echo "saved docs/email/$(version)-$(slug).png: $$(sips -g pixelWidth -g pixelHeight docs/email/$(version)-$(slug).png | awk '/pixel/ { printf "%s ", $$2 }')px, $$(wc -c < docs/email/$(version)-$(slug).png | tr -d ' ') bytes"
	@echo "look at it (no address, no person, no secret), then add this line at the end of the change's CHANGELOG entry, indented two spaces:"
	@echo "  ![What the picture shows](docs/email/$(version)-$(slug).png)"

.PHONY: email-pictures-check
email-pictures-check: ## Check docs/email/ and the CHANGELOG's picture lines against docs/email/README.md's rules (make test runs the same check)
	go run ./cmd/brigade-release-email -images

# ========== Supabase (local stack) ==========

# E0-1: with `brigade` in config.toml's [api] schemas, `supabase start` cannot succeed until a migration has
# created that schema. PostgREST loops on `3F000 schema "brigade" does not exist`, its container never turns
# healthy, and the CLI tears the whole stack down reporting only `supabase_rest_brigade unexpected status 503`
# — which names PostgREST rather than the cause. Fail fast and legibly instead.
.PHONY: migrations-check
migrations-check: ## Fail unless supabase/migrations/ holds at least one .sql file (guards supabase-start; E0-1)
	@ls supabase/migrations/*.sql >/dev/null 2>&1 || { \
	  echo 'supabase/migrations/ holds no .sql file, so `supabase start` cannot succeed:' >&2; \
	  echo 'supabase/config.toml exposes the `brigade` schema, PostgREST loops on' >&2; \
	  echo '  3F000 schema "brigade" does not exist' >&2; \
	  echo 'its container never turns healthy, and the CLI tears the whole stack down reporting only' >&2; \
	  echo '  supabase_rest_brigade unexpected status 503' >&2; \
	  echo 'which names PostgREST rather than the cause (E0-1).' >&2; \
	  echo 'Write the schema migration first: make migration-new name=brigade_schema' >&2; \
	  exit 1; }

.PHONY: supabase-start
supabase-start: migrations-check ## Start the minimal local stack (db, auth, rest, realtime, kong); applies migrations + seed (CI)
	$(supabase) start -x $(supabase_exclude)

.PHONY: supabase-stop
supabase-stop: ## Stop the local stack, keep data
	$(supabase) stop

.PHONY: supabase-clean
supabase-clean: ## Stop the local stack and delete its data (CI)
	$(supabase) stop --no-backup

.PHONY: supabase-status
supabase-status: ## Show URLs and keys of the running stack
	$(supabase) status

# BOTH name sets are written, deliberately. Plan 7.4 renames everything to SUPABASE_* with --override-name,
# but the promoted Phase 0 regression kit under scripts/experiments/ (E0-1, E0-2, E0-6 and E0-6/verify) reads
# the CLI's OWN names -- API_URL, ANON_KEY, JWT_SECRET, PUBLISHABLE_KEY, SECRET_KEY, SERVICE_ROLE_KEY -- via
# its loadEnv(".env.test"). Since the recipe TRUNCATES the file, emitting only the renamed set silently gives
# every one of those drivers an empty string: API_URL is renamed away and ANON_KEY and JWT_SECRET disappear
# entirely. The kit fails for a reason that looks like a broken stack. So: the CLI's native output first,
# then the SUPABASE_* aliases the plan's own test-integration recipe consumes. Writing via a temp file keeps
# a failed `supabase status` from truncating a working .env.test.
.PHONY: supabase-env
supabase-env: ## Write $(env_test) from the running stack, in both name sets (never commit it) (CI)
	@$(supabase) status -o env > $(env_test).tmp
	@{ cat $(env_test).tmp; \
	   echo ''; \
	   echo '# SUPABASE_* aliases (plan 7.4/7.5; consumed by make test-integration).'; \
	   sed -n 's/^API_URL=/SUPABASE_URL=/p'                       $(env_test).tmp; \
	   sed -n 's/^PUBLISHABLE_KEY=/SUPABASE_PUBLISHABLE_KEY=/p'   $(env_test).tmp; \
	   sed -n 's/^SECRET_KEY=/SUPABASE_SECRET_KEY=/p'             $(env_test).tmp; \
	   sed -n 's/^SERVICE_ROLE_KEY=/SUPABASE_SERVICE_ROLE_KEY=/p' $(env_test).tmp; \
	   sed -n 's/^DB_URL=/SUPABASE_DB_URL=/p'                     $(env_test).tmp; \
	 } > $(env_test)
	@rm -f $(env_test).tmp
	@grep -q '^SUPABASE_URL=' $(env_test) || { echo 'supabase-env: alias generation produced no SUPABASE_URL' >&2; exit 1; }

.PHONY: supabase-reset
supabase-reset: migrations-check ## Recreate the local database from migrations + seed
	$(supabase) db reset

.PHONY: migration-new
migration-new: ## Create supabase/migrations/<timestamp>_$(name).sql (usage: make migration-new name=add_x)
	$(supabase) migration new $(name)

# ========== Supabase (hosted project; needs SUPABASE_ACCESS_TOKEN) ==========

# `link` is BROKEN platform-side since about 2026-09-05 and nothing in this repository needs it any more: it
# reveals the legacy service_role key, which Supabase no longer hands to a personal access token, so it dies on
# `LegacyLinkAuthTokenError` for every project and every token (measured 2026-09-10 on CLI 2.116.0 and 2.117.0).
# Kept only because a linked checkout is still what the bare `supabase-push*` targets below read. Prefer
# `make backend-install project=<ref>`, or pass --project-ref yourself.
.PHONY: supabase-link
supabase-link: ## Link a hosted project -- BROKEN upstream; use backend-install or --project-ref (usage: make supabase-link project=<ref>)
	$(supabase) link --project-ref $(project)

.PHONY: supabase-push-dry
supabase-push-dry: ## Show migrations that would be applied to the linked project
	$(supabase) db push --dry-run

.PHONY: supabase-push
supabase-push: ## Apply migrations to the linked project
	$(supabase) db push

# `config push` sends this config.toml WHOLE, and this config.toml describes the LOCAL stack. Measured against
# CLI 2.116.0's own config/push/SIDE_EFFECTS.md (P5-1 brief 1.4): it PATCHes ~100 auth fields and, on a gate that
# is "always processed", PUTs the Postgres settings. Two of the fields it would set are actively harmful on a
# production project: [auth.rate_limit] anonymous_users = 1000, against a hosted default of 30 per hour per IP
# -- a 33x abuse ceiling on a project whose publishable key is handed to every team member by design -- and
# site_url = http://127.0.0.1:3000. `--yes` (which an unattended run needs, and which CI's deploy-staging job
# already passes) auto-confirms every one of those diffs, and the diff-and-confirm loop is the command's only
# safety. P5-1 therefore set the three fields it needed one at a time through the Management API instead
# (scripts/backend-settings.sh). The supported vehicle if a future item wants `config push` back is a
# [remotes.<name>] block whose project_id matches the ref: @supabase/config merges only the keys that block
# declares over the base config, so the first key such a block needs is
#   [remotes.<name>.auth.rate_limit]
#   anonymous_users = 30
.PHONY: supabase-config-push
supabase-config-push: ## DANGEROUS against a production project -- read the comment above (P5-1); needs i_know=1
	@[ -n "$(i_know)" ] || { \
	  echo 'refusing: `config push` sends this config.toml WHOLE, and this config.toml is the LOCAL stack'"'"'s.' >&2; \
	  echo 'Against a hosted project it would set auth.rate_limit.anonymous_users to 1000 (hosted default 30/h/IP)' >&2; \
	  echo 'and site_url to http://127.0.0.1:3000. Use `make backend-install project=<ref>`, which sets the fields' >&2; \
	  echo 'this project actually needs one at a time and reads each one back (P5-1; see the comment above).' >&2; \
	  echo 'If you really mean it: make supabase-config-push i_know=1' >&2; \
	  exit 1; }
	$(supabase) config push

# P5-1, repaired 2026-09-10. Requires SUPABASE_ACCESS_TOKEN in the environment (a personal access token; NEVER
# a file path, never argv, never a repository secret of the keep-alive). The database password is NOT needed:
# every command below passes --project-ref and `db push` mints a temporary login role through the Management
# API with the access token ("Initialising login role...", POST /v1/projects/<ref>/cli/login-role).
#
# NO `link` STEP, and that is not a simplification: `link` is BROKEN against every project and every token.
# Measured 2026-09-10 on CLI 2.116.0 AND 2.117.0 -- `link` fetches GET /v1/projects/<ref>/api-keys?reveal=true
# to read the legacy service_role key, Supabase now refuses that reveal to personal access tokens, and the
# command dies on `LegacyLinkAuthTokenError: ... does not have the necessary privileges`. The proof that this
# is a platform change and not a token problem: the token that deployed wmgtaraqmoufmrnyojzf on 2026-09-05
# fails this way today against that same project. Brigade never needed `link` -- it writes only
# supabase/.temp/, and `db push` / `migration list` take --project-ref directly.
#
# `projects api-keys` prints EVERY key, including the legacy service_role JWT, so its output is filtered to the
# publishable key here: that value is the only one a team member ever receives, and the service-role key must
# never reach a terminal or a CI log (CLAUDE.md).
#
# Idempotent: every settings call reads before it writes and reads back after. `dry=1` stops after the dry run
# and prints the settings diffs without applying anything.
# NOT `config push` -- see the comment on supabase-config-push above for the measurement that rules it out.
# Order is not negotiable: the migrations are pushed BEFORE the schema is exposed. With `brigade` exposed and no
# schema behind it, PostgREST loops on `3F000 schema "brigade" does not exist` (E0-1, migrations-check above).
.PHONY: backend-install
backend-install: ## One-shot hosted backend setup (usage: make backend-install project=<ref> [dry=1])
	@test -n "$(project)" || { echo 'usage: make backend-install project=<ref> [dry=1]' >&2; exit 1; }
	$(supabase) db push --dry-run --project-ref $(project)
	[ -n "$(dry)" ] || $(supabase) db push --yes --project-ref $(project)
	scripts/backend-settings.sh $(project) $(if $(dry),--dry-run,)
	$(supabase) migration list --project-ref $(project)
	$(supabase) projects api-keys --project-ref $(project) --output json | jq -r '(if type == "array" then . else .keys end)[] | select(.type == "publishable") | "publishable key: " + .api_key'

# gateway-install: the hosted mail gateway (Trello cards 48 and 49) on an installed backend. Runs
# scripts/gateway-install.sh, which pushes the brigade_gateway migration, deploys the core functions and the shipped
# connector for the provider, sets the provider's webhook up, joins the gateway member, sets the functions' secrets
# and schedules the tick; see the script's header and docs/mail-connectors.md. Every token comes from the
# environment, never from argv: SUPABASE_ACCESS_TOKEN as for backend-install, and RESEND_API_KEY or
# POSTMARK_SERVER_TOKEN for the provider.
.PHONY: gateway-install
gateway-install: ## Install the hosted mail gateway (usage: make gateway-install project=<ref> from='Name <address>' [team_file=<path to the project's .brigade.json>] [provider=resend|postmark|external] [inbox=<address>] [public_address=<address>] [send_url=<url>] [secret_file=<path>] [rotate=1] [dry=1]; needs SUPABASE_ACCESS_TOKEN and RESEND_API_KEY or POSTMARK_SERVER_TOKEN)
	@test -n "$(project)" && test -n "$(from)" || { echo "usage: make gateway-install project=<ref> from='Name <address>' [team_file=<path>] [provider=resend|postmark|external] [inbox=<address>] [public_address=<address>] [send_url=<url>] [secret_file=<path>] [rotate=1] [dry=1]" >&2; exit 1; }
	SUPABASE="$(supabase)" scripts/gateway-install.sh $(project) --from "$(from)" $(if $(team_file),--team-file "$(team_file)",) $(if $(provider),--provider "$(provider)",) $(if $(inbox),--inbox "$(inbox)",) $(if $(public_address),--public-address "$(public_address)",) $(if $(send_url),--send-url "$(send_url)",) $(if $(secret_file),--secret-file "$(secret_file)",) $(if $(rotate),--rotate,) $(if $(dry),--dry-run,)

# gateway-senders: who may write to the team's mail gateway (card 55). The list lives in the team's gateway row and
# mail-in reads it on every mail, so a change takes effect at once with no redeploy; only SUPABASE_ACCESS_TOKEN is
# needed, from the environment. See scripts/gateway-senders.sh's header and docs/project-owner/configure/mail-senders.md.
.PHONY: gateway-senders
gateway-senders: ## Show or change who may write to the mail gateway (usage: make gateway-senders project=<ref> [team_file=<path to the project's .brigade.json>] [add='qa@example.com,@example.com'] [remove='<entries>'] [clear=1]; needs SUPABASE_ACCESS_TOKEN)
	@test -n "$(project)" || { echo "usage: make gateway-senders project=<ref> [team_file=<path>] [add='<entries>'] [remove='<entries>'] [clear=1]" >&2; exit 1; }
	scripts/gateway-senders.sh $(project) $(if $(team_file),--team-file "$(team_file)",) $(if $(add),--add "$(add)",) $(if $(remove),--remove "$(remove)",) $(if $(clear),--clear,)

# mail-connector-check: a connector's send endpoint checked from the outside (docs/mail-connectors.md).
.PHONY: mail-connector-check
mail-connector-check: ## Check a mail connector's send endpoint (usage: make mail-connector-check send_url=<url> secret_file=<path> [send_to=<address> from='Name <address>'])
	@test -n "$(send_url)" || { echo "usage: make mail-connector-check send_url=<url> secret_file=<path> [send_to=<address> from='Name <address>']" >&2; exit 1; }
	scripts/mail-connector-check.sh "$(send_url)" $(if $(secret_file),--secret-file "$(secret_file)",) $(if $(send_to),--send-to "$(send_to)",) $(if $(from),--from "$(from)",)

# slack-gateway-install: the hosted Slack gateway (card 48). Two runs: the first deploys and prints the app manifest to
# paste at api.slack.com; the second, with SLACK_SECRETS_FILE (or SLACK_BOT_TOKEN and SLACK_SIGNING_SECRET) set, joins
# the gateway member, sets the secrets and schedules the tick. See scripts/slack-gateway-install.sh's header.
.PHONY: slack-gateway-install
slack-gateway-install: ## Install the hosted Slack gateway (usage: make slack-gateway-install project=<ref> [team_file=<path to the project's .brigade.json>] [dry=1]; first run prints the manifest, second run needs SLACK_SECRETS_FILE)
	@test -n "$(project)" || { echo "usage: make slack-gateway-install project=<ref> [team_file=<path>] [dry=1]" >&2; exit 1; }
	SUPABASE="$(supabase)" scripts/slack-gateway-install.sh $(project) $(if $(team_file),--team-file "$(team_file)",) $(if $(dry),--dry-run,)

# functions-check: the Edge Functions under supabase/functions/ — formatted, type-checked and unit-tested with Deno,
# fetched through npx like the Supabase CLI (no global install). CI runs it in the `fast` job.
.PHONY: functions-check
functions-check: ## Format-check, type-check and unit-test supabase/functions/ with Deno (CI)
	cd supabase/functions && $(deno) fmt --check . && $(deno) task check && $(deno) task test

# ========== Git ==========

.PHONY: pull
pull: ## Merge origin into the current branch (plain merge — never rebase; no editor)
	git pull --no-edit

# lint is in the chain since work item 423 (the owner's ruling of 2026-11-23): twice a push that had passed the
# chain turned master red in CI's `lint` job (77579966, e3e07811). It runs after the pull, so that what is linted
# is the merged tree, the one that is pushed, and before build and test, so that a fault stops the push in seconds
# and not after the suite. Nothing is staged before every prerequisite has passed.
# The staging, the commit and the push are scripts/commit-push.sh, which says what each does (work item 443):
# with nothing to commit the chain goes on and pushes what is ahead of origin, a merge a session concluded for
# one, where it used to stop at git's "nothing to commit". A message is required when there is something to
# commit.
.PHONY: commit
commit: typecheck pull lint build test ## Typecheck, pull, lint, build, test, stage, commit (usage: make commit message="..."; with nothing to commit it says so and ends well)
	scripts/commit-push.sh commit "$(message)"

.PHONY: push
push: commit ## commit + push (with nothing to commit, pushes what is ahead of origin; with nothing ahead either, says so)
	scripts/commit-push.sh push

# Default target
.DEFAULT_GOAL := help
