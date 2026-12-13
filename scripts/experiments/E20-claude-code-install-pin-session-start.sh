#!/bin/sh
# Experiment E20, parts F and G (work item 543): does Claude Code's own update at a session's start move an install
# made from today's relative entry to a pinned one? Report: docs/experiments/E20-claude-code-install-pin.md.
#
# usage: scripts/experiments/E20-claude-code-install-pin-session-start.sh <scratch directory> <token file | --browser>
#
# A profile with no account never runs that update (part B4 of E20-claude-code-install-pin.sh), so these parts sign
# one throwaway profile in, each by the owner's word of 2026-12-13 recorded on work item 543.
#
# <token file> (part F): the Claude Code OAuth token the agent workflows run on. The file holds a line
#   - CLAUDE_CODE_OAUTH_TOKEN (...): <the token>
# (the owner's gitignored CLAUDE.user.md). The token is read from that file by the one shell that starts the
# session, put into that session's environment and nowhere else: never on a command line, in this script, in a
# file or in what this script prints. Before any line of the session's debug log is printed, the log and every
# file of the profile are searched for the token, by a reader that takes it from the same file.
#
# --browser (part G, the owner's fallback): no token. The profile is first opened in a session of its own that the
# owner attaches to and signs in from with /login, at a browser. The script waits for the sign-in, ends that
# session, and only then moves the pin and starts the measured session, signed in by what the sign-in stored.
# Claude Code keeps that credential in the login keychain, not in the profile, and reaches that keychain only
# under the user's own HOME: a first run with the throwaway HOME (2026-12-13, 21:15) stored nothing, and its
# measured session was not signed in. So in this mode the two sessions run with the real HOME (the profile is
# still CLAUDE_CONFIG_DIR under the scratch directory, and git still goes over https only), and the script waits
# for a keychain item whose service begins "Claude Code" that was not there when it started; it prints that
# item's name, and nothing else of it, so that it can be removed by name afterwards. Claude Code also registers
# its claude-cli:// URL handler app under $HOME/Applications at a sign-in. Nothing of the account is printed: a
# line with an @ is dropped, and the debug log's lines are printed only when no line of it carries an sk-ant-
# string.
#
# Either way the measured session is sent no prompt, and so it cannot show the update: Claude Code runs it only
# after a session's first message (the report's answer 5). The run that showed it was done by hand afterwards,
# in the profile part G left: one session sent one short prompt, then watched for 14 minutes. macOS, tmux, push access to origin. It makes the branch
# measure-543-start on origin and deletes it at the end. The profile stays under the scratch directory: remove it
# afterwards.
set -eu

[ $# -eq 2 ] || { echo "usage: $0 <scratch directory> <token file | --browser>" >&2; exit 2; }
mkdir -p "$1"
scratch=$(cd "$1" && pwd -P)
if [ "$2" = --browser ]; then
  token_file=
else
  token_file=$(cd "$(dirname "$2")" && pwd -P)/$(basename "$2")
  [ -f "$token_file" ] || { echo "no file $token_file" >&2; exit 2; }
fi
here=$(cd "$(dirname "$0")/../.." && pwd -P)
branch=measure-543-start
url=https://github.com/appshapes/brigade.git
origin=$(git -C "$here" remote get-url origin)
if git ls-remote --exit-code --heads "$origin" "$branch" >/dev/null 2>&1; then
  echo "$branch is on origin already: delete it first" >&2; exit 2
fi
repo=$scratch/repo
home=$scratch/home
session_home=$home
[ -n "$token_file" ] || session_home=$HOME
work=$scratch/work
p=pT
sock=e20f
mkdir -p "$home" "$work"
[ -d "$repo/.git" ] || git clone -q "$origin" "$repo"
git -C "$repo" fetch -q --tags origin master
# A run that stops early, by a failing step or by Ctrl-C in a wait, still ends its sessions and deletes its branch
# from origin; and a scratch clone a stopped run left changed is put back before the branch is made from it.
cleanup() {
  trap - EXIT INT TERM
  tmux -L "$sock" kill-server 2>/dev/null || true
  git -C "$repo" checkout -q --detach 2>/dev/null || true
  git -C "$repo" push -q origin --delete "$branch" 2>/dev/null || true
}
trap cleanup EXIT
trap 'exit 130' INT TERM
git -C "$repo" reset -q --hard
git -C "$repo" clean -q -fd
R62=$(git -C "$repo" rev-parse 'v0.62.0^{commit}')
R63=$(git -C "$repo" rev-parse 'v0.63.0^{commit}')
TIP=$(git -C "$repo" rev-parse origin/master)

say() { printf '\n%s\n' "$*"; }
cc() {
  env -i HOME="$home" PATH="$PATH" TERM=dumb CLAUDE_CONFIG_DIR="$scratch/$p" GIT_SSH_COMMAND=false claude "$@" 2>&1 | sed 's/^/   | /'
}
field() {
  python3 - "$scratch/$p/plugins/installed_plugins.json" "$1" <<'PY'
import json, sys
try:
    e = json.load(open(sys.argv[1]))["plugins"]["brigade@brigade"][0]
except Exception:
    sys.exit(0)
print(e.get(sys.argv[2], ""))
PY
}
name() {
  case $1 in "$R62") echo "$1 (v0.62.0)" ;; "$R63") echo "$1 (v0.63.0)" ;; *) echo "$1" ;; esac
}
state() { echo "   recorded: version $(field version), commit $(name "$(field gitCommitSha)")"; }
modes() { (cd "$1" && find . -path ./.in_use -prune -o -type f -exec stat -f '%Sp %N' {} + | sort -k2); }
same() {
  want=$scratch/want-$1
  if [ ! -d "$want" ]; then mkdir -p "$want"; git -C "$repo" archive "$1" plugin | tar -x -C "$want"; fi
  got=$(field installPath)
  modes "$want/plugin" > "$scratch/modes-want"; modes "$got" > "$scratch/modes-got"
  if diff -r -x .in_use "$want/plugin" "$got" >/dev/null && cmp -s "$scratch/modes-want" "$scratch/modes-got"; then
    echo "   cached: $(name "$1")'s plugin/, byte for byte and mode for mode"
  else
    echo "   cached: NOT $(name "$1")'s plugin/"; diff -rq -x .in_use "$want/plugin" "$got" | sed 's/^/     /' || true
  fi
}
pin_entry() {
  python3 - "$repo/.claude-plugin/marketplace.json" "$1" "$url" <<'PY'
import json, sys
path, sha, url = sys.argv[1:]
m = json.load(open(path))
m["plugins"][0]["source"] = {"source": "git-subdir", "url": url, "path": "plugin", "sha": sha}
open(path, "w").write(json.dumps(m, indent=2) + "\n")
PY
}
# Searches the debug log and every file of the profile for the token, which it reads from the token file itself;
# prints only a count, and fails when any file holds it.
token_check() { # <debug log> <profile directory>
  python3 - "$token_file" "$1" "$2" <<'PY'
import os, re, sys
tf, log, prof = sys.argv[1:]
tok = None
for line in open(tf, encoding="utf-8", errors="replace"):
    m = re.match(r"^- CLAUDE_CODE_OAUTH_TOKEN[^:]*:\s*(\S+)\s*$", line)
    if m:
        tok = m.group(1).encode()
if not tok:
    print("   token check: no token line in the token file"); sys.exit(1)
hits = []
paths = [log]
for root, dirs, files in os.walk(prof):
    paths += [os.path.join(root, f) for f in files]
for path in paths:
    try:
        data = open(path, "rb").read()
    except OSError:
        continue
    if tok in data or tok[-24:] in data:
        hits.append(path)
print("   token check: %d files searched, %d hold the token or its last 24 characters" % (len(paths), len(hits)))
sys.exit(1 if hits else 0)
PY
}
keychain() { # the login keychain's items whose service begins "Claude Code", names only
  security dump-keychain 2>/dev/null | sed -n 's/^ *"svce"<blob>="\(Claude Code[^"]*\)".*/\1/p' | sort -u
}
# A launcher for a session in the profile: with a token file it holds that file's path, never the token (the shell
# that runs it reads the token into a variable and exports it to claude alone); with --browser, no credential.
launcher() { # <launcher file> <debug log>
  {
    echo '#!/bin/sh'
    printf 'cd %s\n' "$work"
    if [ -n "$token_file" ]; then
      printf "CLAUDE_CODE_OAUTH_TOKEN=\$(sed -n 's/^- CLAUDE_CODE_OAUTH_TOKEN[^:]*: *\\\\([^ ]*\\\\) *\$/\\\\1/p' %s)\n" "$token_file"
      echo 'export CLAUDE_CODE_OAUTH_TOKEN'
    fi
    printf 'claude --debug-file %s\n' "$2"
    echo 'echo EXITED $?; sleep 3600'
  } > "$1"
}
open_session() { # <tmux name> <launcher file>
  tmux -L "$sock" new-session -d -s "$1" -x 200 -y 50 \
    "env -i HOME=$session_home TERM=xterm-256color CLAUDE_CONFIG_DIR=$scratch/$p GIT_SSH_COMMAND=false PATH='$PATH' sh $2"
}
home_state() { # what a session may write in the real HOME: the URL handler, the claude link, the versions
  h="$HOME/Applications/Claude Code URL Handler.app"
  if [ -d "$h" ]; then
    echo "handler Info.plist $(shasum -a 256 "$h/Contents/Info.plist" | cut -c1-16), link $(readlink "$h/Contents/MacOS/claude")"
  else
    echo "handler: none"
  fi
  echo "HOME/.local/bin/claude -> $(readlink "$HOME/.local/bin/claude")"
  echo "versions: $(find "$HOME/.local/share/claude/versions" -mindepth 1 -maxdepth 1 -exec basename {} \; | sort | tr '\n' ' ')"
}
signed_in() { # the profile's .claude.json has an account; nothing of it is printed
  python3 - "$scratch/$p/.claude.json" <<'PY'
import json, sys
c = json.load(open(sys.argv[1]))
sys.exit(0 if c.get("oauthAccount") else 1)
PY
}
move_pin() {
  say "F2. The branch's entry becomes a pin to v0.63.0's commit, and its own plugin/ becomes master's."
  git -C "$repo" checkout -q "$TIP" -- plugin
  pin_entry "$R63"
  git -C "$repo" add -A
  git -C "$repo" commit -q -m "543: Measurement only (E20): the entry becomes a pin to v0.63.0's commit"
  git -C "$repo" push -q origin "HEAD:refs/heads/$branch" 2>&1 | grep -v '^remote:' || true
}

echo "E20 part $( [ -n "$token_file" ] && echo F || echo G ) on Claude Code $(claude --version 2>/dev/null), $(date -u +%Y-%m-%dT%H:%MZ)"

git -C "$repo" checkout -q -B "$branch" "$R62"
git -C "$repo" push -q origin "HEAD:refs/heads/$branch" 2>&1 | grep -v '^remote:' || true

say "F1. A fresh profile adds the marketplace at $branch, v0.62.0's own commit with today's relative entry, and installs."
cc plugin marketplace add "appshapes/brigade#$branch"
cc plugin install brigade@brigade
state; same "$R62"
python3 - "$scratch/$p/plugins/known_marketplaces.json" <<'PY'
import json, sys
k = json.load(open(sys.argv[1])); k["brigade"]["autoUpdate"] = True
json.dump(k, open(sys.argv[1], "w"), indent=2)
PY
echo "   autoUpdate set to true, as the /plugin screen's toggle writes it and as the owner's own profile holds it"
python3 - "$scratch/$p/.claude.json" "$work" <<'PY'
import json, os, sys
path, d = sys.argv[1:]
c = json.load(open(path)) if os.path.exists(path) else {}
c["hasCompletedOnboarding"] = True
c.setdefault("projects", {})[d] = {"hasTrustDialogAccepted": True}
json.dump(c, open(path, "w"), indent=2)
PY

if [ -z "$token_file" ]; then
  say "G1. The owner signs the profile in: a session at the prompt, sent nothing, for him to attach to and run /login in."
  keychain > "$scratch/keychain-before"
  home_state > "$scratch/home-before"
  echo "   keychain items whose service begins \"Claude Code\", before: $(wc -l < "$scratch/keychain-before" | tr -d ' ')"
  launcher "$scratch/session-G1.sh" "$scratch/debug-G1.log"
  open_session login "$scratch/session-G1.sh"
  echo "   attach with: tmux -L $sock attach -t login"
  t0=$(date +%s)
  until signed_in && [ -n "$(keychain | comm -13 "$scratch/keychain-before" -)" ]; do
    if [ $(($(date +%s) - t0)) -ge 3600 ]; then
      echo "   no sign-in within an hour: stopped"
      exit 1
    fi
    sleep 5
  done
  echo "   signed in after $(($(date +%s) - t0)) s"
  sleep 10
  tmux -L "$sock" kill-session -t login 2>/dev/null || true
  keychain > "$scratch/keychain-after"
  echo "   keychain items new since G1 (service names):"
  comm -13 "$scratch/keychain-before" "$scratch/keychain-after" | sed 's/^/     /'
  state
fi
move_pin

say "F3. A signed-in interactive session in that profile, sent nothing, for up to 15 minutes."
log=$scratch/debug-F3.log
launcher "$scratch/session-F3.sh" "$log"
open_session start "$scratch/session-F3.sh"
t0=$(date +%s); moved=no
while [ $(($(date +%s) - t0)) -lt 900 ]; do
  got=$(field gitCommitSha)
  if [ -n "$got" ] && [ "$got" != "$R62" ]; then moved=yes; break; fi
  sleep 5
done
echo "   moved: $moved, after $(($(date +%s) - t0)) s"
sleep 5
if tmux -L "$sock" capture-pane -p -t start | grep -q -F 'EXITED'; then echo "   the session exited on its own"; fi
tmux -L "$sock" capture-pane -p -t start | grep -i -E 'reload-plugins|plugins? (were )?updated|not logged in|invalid' | grep -v '@' | sed 's/^/   screen: /' || true
tmux -L "$sock" kill-server 2>/dev/null || true
if [ -z "$token_file" ]; then
  if grep -q -F 'sk-ant-' "$log"; then
    echo "   the debug log carries an sk-ant- string: its lines are not printed"
  else
    grep -i -E 'autoupdate|auto-update|marketplace|bootstrap|reload' "$log" | grep -v '@' | sed -e "s#$scratch#<scratch>#g" -e 's/^/   log: /' | cut -c1-220 | head -n 30 || true
  fi
elif token_check "$log" "$scratch/$p"; then
  grep -i -E 'autoupdate|auto-update|marketplace|bootstrap|oauth|reload' "$log" | sed -e "s#$scratch#<scratch>#g" -e 's/^/   log: /' | cut -c1-220 | head -n 30 || true
else
  echo "   the debug log's lines are not printed"
fi
state; same "$R63"
if [ -z "$token_file" ]; then
  home_state > "$scratch/home-after"
  if cmp -s "$scratch/home-before" "$scratch/home-after"; then
    echo "   the real HOME's handler, claude link and versions: as before ($(head -n 1 "$scratch/home-after"))"
  else
    echo "   the real HOME changed:"; diff "$scratch/home-before" "$scratch/home-after" | sed 's/^/     /' || true
  fi
fi

cleanup
say "Done. $branch is deleted from origin. The profile $scratch/$p and its debug logs stay: remove them$( [ -z "$token_file" ] && echo ", and the keychain item named above")."
