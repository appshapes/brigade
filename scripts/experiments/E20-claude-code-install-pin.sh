#!/bin/sh
# Experiment E20 (work item 543): a Claude Code install of Brigade pinned to a release's commit by the marketplace
# entry, measured on this repository, public, over https. Report: docs/experiments/E20-claude-code-install-pin.md.
#
# usage: scripts/experiments/E20-claude-code-install-pin.sh <a scratch directory outside the repository>
#
# macOS only (sandbox-exec takes the network away; stat -f reads modes). Needs push access to origin, tmux, go
# and make. It makes two branches on origin, measure-543-pinned and measure-543-relative, that only this script
# writes, and deletes them at the end; it refuses to start while either exists. Nothing on master changes.
#
# Every Claude Code command runs in a configuration directory of its own under the scratch directory
# (CLAUDE_CONFIG_DIR), with a throwaway HOME and GIT_SSH_COMMAND=false: a member with no ssh key for GitHub, so
# both the marketplace's clone and the pinned clone go over https. No profile is signed in and no model is
# called: `claude plugin ...` needs no account, and the two interactive sessions it starts (for Claude Code's own
# update at a session's start, and for `make plugin-dev`'s command line) sit at the prompt, "Not logged in", and
# are sent nothing.
#
# It prints, after each step, the version and the commit Claude Code recorded in installed_plugins.json and
# whether the cached plugin is a named commit's plugin/ byte for byte and mode for mode. Its profiles, traces and
# debug logs stay in the scratch directory for reading afterwards.
set -eu

[ $# -eq 1 ] || { echo "usage: $0 <scratch directory outside the repository>" >&2; exit 2; }
mkdir -p "$1"
scratch=$(cd "$1" && pwd -P)
here=$(cd "$(dirname "$0")/../.." && pwd -P)
case $scratch/ in "$here"/*) echo "the scratch directory is inside the repository" >&2; exit 2 ;; esac
for tool in claude tmux sandbox-exec go make python3; do
  command -v "$tool" >/dev/null 2>&1 || { echo "$tool is not on PATH" >&2; exit 2; }
done

pinned_branch=measure-543-pinned
relative_branch=measure-543-relative
url=https://github.com/appshapes/brigade.git
origin=$(git -C "$here" remote get-url origin)
if git ls-remote --exit-code --heads "$origin" "$pinned_branch" "$relative_branch" >/dev/null 2>&1; then
  echo "a measurement branch is on origin already: delete $pinned_branch and $relative_branch first" >&2
  exit 2
fi

repo=$scratch/repo
home=$scratch/home
work=$scratch/work
sock=e20-$$
offline='(version 1)(allow default)(deny network*)'
mkdir -p "$home" "$work"
[ -d "$repo/.git" ] || git clone -q "$origin" "$repo"
git -C "$repo" fetch -q --tags origin master
# A run that stops early, by a failing step or by Ctrl-C in a wait, still ends its sessions and deletes its branches
# from origin; and a scratch clone a stopped run left changed is put back before the branches are made from it.
cleanup() {
  trap - EXIT INT TERM
  tmux -L "$sock" kill-server 2>/dev/null || true
  git -C "$repo" checkout -q --detach 2>/dev/null || true
  git -C "$repo" push -q origin --delete "$pinned_branch" "$relative_branch" 2>/dev/null || true
}
trap cleanup EXIT
trap 'exit 130' INT TERM
git -C "$repo" reset -q --hard
git -C "$repo" clean -q -fd
R62=$(git -C "$repo" rev-parse 'v0.62.0^{commit}')
R63=$(git -C "$repo" rev-parse 'v0.63.0^{commit}')
TIP=$(git -C "$repo" rev-parse origin/master)

say() { printf '\n%s\n' "$*"; }
ms() { python3 -c 'import time; print(int(time.time() * 1000))'; }
name() { # <commit>: the commit, short, with what it is
  case $1 in
    "$R62") echo "${1%"${1#???????}"} (v0.62.0)" ;;
    "$R63") echo "${1%"${1#???????}"} (v0.63.0)" ;;
    "$TIP") echo "${1%"${1#???????}"} (origin/master when the run began)" ;;
    *)      echo "${1%"${1#???????}"}" ;;
  esac
}

# A member's command line: no ssh key for GitHub, nothing of this machine's own configuration. `trace` names a
# file for GIT_TRACE.
cc() { # <profile> <claude arguments...>
  p=$1; shift
  env -i HOME="$home" PATH="$PATH" TERM=dumb CLAUDE_CONFIG_DIR="$scratch/$p" GIT_SSH_COMMAND=false \
    GIT_TRACE="${trace:-0}" claude "$@" 2>&1 | sed 's/^/   | /'
}
# The same with no network at all.
cc_offline() { # <profile> <claude arguments...>
  p=$1; shift
  env -i HOME="$home" PATH="$PATH" TERM=dumb CLAUDE_CONFIG_DIR="$scratch/$p" GIT_SSH_COMMAND=false \
    sandbox-exec -p "$offline" claude "$@" 2>&1 | sed 's/^/   | /'
}

record() { # <profile> <field>: one field of the brigade install's record, or nothing
  python3 - "$scratch/$1/plugins/installed_plugins.json" "$2" <<'PY'
import json, sys
try:
    e = json.load(open(sys.argv[1]))["plugins"]["brigade@brigade"][0]
except Exception:
    sys.exit(0)
v = e.get(sys.argv[2], "")
print(json.dumps(v, sort_keys=True) if isinstance(v, dict) else v)
PY
}
state() { # <profile>
  if [ -z "$(record "$1" version)" ]; then echo "   no brigade install recorded"; return; fi
  echo "   recorded: version $(record "$1" version), commit $(name "$(record "$1" gitCommitSha)"), entry $(record "$1" entryDeclarations)"
}
modes() { (cd "$1" && find . -path ./.in_use -prune -o -type f -exec stat -f '%Sp %N' {} + | sort -k2); }
same() { # <profile> <commit>: is the cached plugin that commit's plugin/, byte for byte and mode for mode?
  want=$scratch/want-$2
  if [ ! -d "$want" ]; then mkdir -p "$want"; git -C "$repo" archive "$2" plugin | tar -x -C "$want"; fi
  got=$(record "$1" installPath)
  modes "$want/plugin" > "$scratch/modes-want"
  modes "$got" > "$scratch/modes-got"
  if diff -r -x .in_use "$want/plugin" "$got" >/dev/null && cmp -s "$scratch/modes-want" "$scratch/modes-got"; then
    echo "   cached: $(name "$2")'s plugin/, byte for byte and mode for mode ($(wc -l < "$scratch/modes-want" | tr -d ' ') files; Claude Code's own .in_use marker aside)"
  else
    echo "   cached: NOT $(name "$2")'s plugin/:"
    diff -rq -x .in_use "$want/plugin" "$got" | sed 's/^/     /' || true
  fi
}
known() { # <profile>
  python3 - "$scratch/$1/plugins/known_marketplaces.json" <<'PY'
import json, sys
m = json.load(open(sys.argv[1]))["brigade"]
print("   marketplace: source %s, autoUpdate %s" % (json.dumps(m["source"], sort_keys=True), m.get("autoUpdate", "(absent)")))
PY
  echo "   marketplace clone's remote: $(git -C "$scratch/$1/plugins/marketplaces/brigade" remote get-url origin)"
}
auto_update_on() { # <profile>: what the /plugin screen's toggle writes, and what the owner's own profile holds
  python3 - "$scratch/$1/plugins/known_marketplaces.json" <<'PY'
import json, sys
k = json.load(open(sys.argv[1])); k["brigade"]["autoUpdate"] = True
json.dump(k, open(sys.argv[1], "w"), indent=2)
PY
}
clones() { # <trace file>: the git commands that fetched something (no file: git never ran)
  if [ ! -f "$1" ]; then echo "   git: none ran"; return; fi
  grep -o 'built-in: git \(clone\|fetch\|sparse-checkout\|read-tree\).*' "$1" | sed -e 's/^built-in: /   git: /' -e "s#$scratch#<scratch>#g" | cut -c1-160 || true
}

# The marketplace file of the clone's working tree: Brigade's own entry, with the source pinned to a commit.
pin_entry() { # <commit>
  python3 - "$repo/.claude-plugin/marketplace.json" "$1" "$url" <<'PY'
import json, sys
path, sha, url = sys.argv[1:]
m = json.load(open(path))
m["plugins"][0]["source"] = {"source": "git-subdir", "url": url, "path": "plugin", "sha": sha}
open(path, "w").write(json.dumps(m, indent=2) + "\n")
PY
}
commit_push() { # <branch> <message>
  git -C "$repo" add -A
  git -C "$repo" commit -q -m "543: Measurement only (E20): $2"
  git -C "$repo" push -q origin "HEAD:refs/heads/$1" 2>&1 | grep -v '^remote:' || true
}

# An interactive session in tmux, at the prompt and sent nothing. Its debug log is the evidence.
session() { # <tmux name> <profile> <directory> <debug log> <offline: yes|no> [claude arguments...]
  t=$1 p=$2 d=$3 log=$4 off=$5; shift 5
  python3 - "$scratch/$p/.claude.json" "$d" <<'PY'
import json, os, sys
path, d = sys.argv[1:]
c = json.load(open(path)) if os.path.exists(path) else {}
c["hasCompletedOnboarding"] = True
c.setdefault("projects", {})[d] = {"hasTrustDialogAccepted": True}
json.dump(c, open(path, "w"), indent=2)
PY
  wrap=$scratch/session-$t.sh
  {
    echo '#!/bin/sh'
    printf 'cd %s\n' "$d"
    if [ "$off" = yes ]; then sb="sandbox-exec -p '$offline' "; else sb=; fi
    printf 'env -i HOME=%s PATH="%s" TERM=xterm-256color CLAUDE_CONFIG_DIR=%s GIT_SSH_COMMAND=false %sclaude --debug-file %s %s\n' \
      "$home" "$PATH" "$scratch/$p" "$sb" "$log" "$*"
    echo 'echo EXITED $?; sleep 3600'
  } > "$wrap"
  tmux -L "$sock" new-session -d -s "$t" -x 200 -y 50 "sh $wrap"
}
end_session() { tmux -L "$sock" kill-session -t "$1" 2>/dev/null || true; }

echo "E20 on Claude Code $(claude --version 2>/dev/null), $(date -u +%Y-%m-%dT%H:%MZ)"
echo "v0.62.0 = $R62; v0.63.0 = $R63; origin/master = $TIP"
echo "plugin.json at origin/master: version $(git -C "$repo" show "$TIP:plugin/.claude-plugin/plugin.json" | python3 -c 'import json,sys; print(json.load(sys.stdin)["version"])')"
echo "plugin/ differs between v0.63.0 and origin/master in:"
git -C "$repo" diff --stat "$R63" "$TIP" -- plugin | sed 's/^/   /'

# ==== A. A fresh install from a pinned entry =====================================================================
git -C "$repo" checkout -q -B "$pinned_branch" "$TIP"
pin_entry "$R62"
commit_push "$pinned_branch" "the Claude Code entry pinned to v0.62.0's commit"

say "A1. A fresh profile adds the marketplace at $pinned_branch, whose entry pins v0.62.0 and whose own plugin/ is master's, and installs."
cc pA plugin marketplace add "appshapes/brigade#$pinned_branch"
known pA
trace=$scratch/trace-A1.log; t0=$(ms); cc pA plugin install brigade@brigade; t1=$(ms); trace=
echo "   install took $((t1 - t0)) ms; the git commands it ran:"
clones "$scratch/trace-A1.log"
state pA; same pA "$R62"

say "A2. Between a release's publication and the pin's commit: master holds the release, the entry still names the one before. An ordinary update."
cc pA plugin marketplace update brigade
cc pA plugin update brigade@brigade
cc pA plugin list
state pA; same pA "$R62"

say "A3. The pin moves to v0.63.0's commit, as release-pin.sh would move it. An ordinary update."
pin_entry "$R63"
commit_push "$pinned_branch" "the entry pinned to v0.63.0's commit"
cc pA plugin marketplace update brigade
trace=$scratch/trace-A3.log; t0=$(ms); cc pA plugin update brigade@brigade; t1=$(ms); trace=
echo "   update took $((t1 - t0)) ms"
state pA; same pA "$R63"

say "A4. The pin moves to origin/master, a later commit with the same version. An ordinary update."
pin_entry "$TIP"
commit_push "$pinned_branch" "the entry pinned to master's commit, the same version"
cc pA plugin marketplace update brigade
cc pA plugin update brigade@brigade
state pA; same pA "$R63"
pin_entry "$R63"
commit_push "$pinned_branch" "the entry pinned to v0.63.0's commit again"

# ==== B. An install from today's relative entry, then the entry becomes a pin ====================================
git -C "$repo" checkout -q -B "$relative_branch" "$R62"
git -C "$repo" push -q origin "HEAD:refs/heads/$relative_branch" 2>&1 | grep -v '^remote:' || true

say "B1. Three fresh profiles add the marketplace at $relative_branch, which is v0.62.0's own commit: today's entry, \"./plugin\"."
for p in pB pS pOR; do cc "$p" plugin marketplace add "appshapes/brigade#$relative_branch"; done
known pB
trace=$scratch/trace-B1.log; t0=$(ms); cc pB plugin install brigade@brigade; t1=$(ms); trace=
echo "   install took $((t1 - t0)) ms; the git commands it ran:"
clones "$scratch/trace-B1.log"
state pB; same pB "$R62"
cc pS plugin install brigade@brigade
auto_update_on pS
echo "   pS: autoUpdate set to true, as the /plugin screen's toggle writes it"
state pS; same pS "$R62"

say "C1. No network: a fresh install from the relative entry, the marketplace already added."
cc_offline pOR plugin install brigade@brigade
state pOR

say "B2. The branch's entry becomes a pin to v0.63.0's commit, and its own plugin/ becomes master's (the same version, later work)."
git -C "$repo" checkout -q "$TIP" -- plugin
pin_entry "$R63"
commit_push "$relative_branch" "the entry becomes a pin to v0.63.0's commit; plugin/ is master's"

say "B3. pB: an ordinary update."
cc pB plugin marketplace update brigade
cc pB plugin update brigade@brigade
state pB; same pB "$R63"

say "B4. pS: Claude Code's own update at a session's start. An interactive session, sent nothing, for up to 12 minutes."
session start pS "$work" "$scratch/debug-B4.log" no
t0=$(date +%s); moved=no
while [ $(($(date +%s) - t0)) -lt 720 ]; do
  got=$(record pS gitCommitSha)
  if [ -n "$got" ] && [ "$got" != "$R62" ]; then moved=yes; break; fi
  sleep 5
done
echo "   moved: $moved, after $(($(date +%s) - t0)) s"
grep -i -E 'autoupdate|auto-update|updated plugin|marketplace.*(update|refresh)' "$scratch/debug-B4.log" | sed -e "s#$scratch#<scratch>#g" -e 's/^/   log: /' | cut -c1-200 | head -n 12 || true
tmux -L "$sock" capture-pane -p -t start | grep -i -E 'reload|updated|plugin' | grep -v '@' | sed 's/^/   screen: /' || true
end_session start
state pS; same pS "$R63"

# ==== C. No network ==============================================================================================
say "C2. No network: a fresh install from the pinned entry, the marketplace already added."
cc pOP plugin marketplace add "appshapes/brigade#$pinned_branch"
cc_offline pOP plugin install brigade@brigade
state pOP

say "C3. No network, an install that is there (pB, pinned): an update, and a session's start."
cc_offline pB plugin marketplace update brigade
cc_offline pB plugin update brigade@brigade
state pB
session offline pB "$work" "$scratch/debug-C3.log" yes
sleep 25
grep -F 'for plugin brigade' "$scratch/debug-C3.log" | sed -e "s#$scratch#<scratch>#g" -e 's/^/   log: /' | cut -c1-200 | head -n 3 || true
tmux -L "$sock" capture-pane -p -t offline | grep -E 'EXITED|Claude Code v' | sed 's/^/   screen: /' || true
end_session offline

# ==== D. The cost of the second clone ============================================================================
say "D1. The second clone by hand, as the A1 trace ran it, at v0.63.0's commit."
d=$scratch/second-clone-$$
t0=$(ms)
git clone -q --no-local --depth 1 --filter=tree:0 --no-checkout -- "$url" "$d"
git -C "$d" sparse-checkout set --cone -- plugin
git -C "$d" fetch -q --depth 1 origin "$R63"
git -C "$d" read-tree -u --reset "$R63"
t1=$(ms)
echo "   $((t1 - t0)) ms; .git holds $(du -sk "$d/.git" | cut -f1) KiB; the working tree $(du -sk "$d/plugin" | cut -f1) KiB"
echo "   the marketplace's own clone (pB, depth 1): .git $(du -sk "$scratch/pB/plugins/marketplaces/brigade/.git" | cut -f1) KiB"

# ==== E. The repository's own checks and make plugin-dev with the pinned entry ===================================
git -C "$repo" checkout -q "$pinned_branch"
say "E1. make plugin-check on $pinned_branch (entry pinned to v0.63.0)."
(cd "$repo" && make plugin-check 2>&1 | tail -n 3 | sed 's/^/   | /') || true
say "E2. claude plugin validate . (make plugin-validate's first line)."
(cd "$repo" && cc pE plugin validate .) || true
say "E3. go test ./scripts/ci -run TestManifests (make test holds the entry's form)."
(cd "$repo" && go test ./scripts/ci -run 'TestManifests' 2>&1 | grep -E 'marketplace|^(ok|FAIL|---)' | head -n 6 | sed 's/^/   | /') || true
say "E4. make plugin-dev's own command line, with --debug-file added, in a fresh profile."
dev=$(cd "$repo" && make -n plugin-dev 2>/dev/null | grep -E 'claude .*--plugin-dir' | sed 's/.* claude /claude /')
echo "   make -n plugin-dev runs: $dev"
session dev pE "$repo" "$scratch/debug-E4.log" no --plugin-dir ./plugin
sleep 20
grep -F 'for plugin brigade' "$scratch/debug-E4.log" | sed -e "s#$scratch#<scratch>#g" -e 's/^/   log: /' | cut -c1-200 | head -n 3 || true
end_session dev

# ==== cleanup ====================================================================================================
cleanup
say "Done. The two branches are deleted from origin; the profiles, traces and debug logs are under the scratch directory."
