#!/bin/sh
# usage: scripts/experiments/E22-work-item-stands.sh      (run from the repository root after `make build`)
#
# The live proof of what work item 609's skills move a session to do (ADR 0068): real Claude Code sessions, headless
# (`claude -p`), with the plugin and the binary of this checkout (or of the one E22_TREE names), in a throwaway
# project whose team has a board, on the fs adapter. The rig is E18's. Each leg is one session given a person's words:
#   done     "work item N is finished with" ends it with `done`;
#   dropped  "forget work item N" ends it with `dropped`;
#   ask      "close work item N", with nothing that says how it ended, makes the session ask which of the three it is
#            and change nothing. E22_RUNS sessions of it (3), because one that guesses once is a fault;
#   told     the same words, where the work item's last comment says the work was done: `done`, unasked;
#   later    "work item N: not now" puts it off;
#   member   `/brigade:work-item-start N` on one that needs another member's word: the session enters the wait;
#   other    the same on one that needs another work item first: the session enters that wait;
#   list     "what is on the brigade board?" leaves out what was put off, and says that something was;
#   next     `/brigade:work-item-next 5` offers nothing that waits or is put off, names apart the one that says in words
#            that it waits with no wait entered, with the command that enters it, and changes nothing.
# The legs before `list` run side by side, each on work items of its own; the last two run when those have ended.
#
# It needs a logged-in Claude Code and costs model calls, so it never runs in CI. Everything Brigade touches is under
# one temporary root, removed at the end; the user's real CLAUDE_CONFIG_DIR is kept for the `claude` runs alone (the
# login lives there), and the transcripts they write under it are removed by name.
#
# Output: one `ok:`/`FAIL:` line per assertion, then the teardown. The evidence (each session's stream, commands and
# answer) is kept under .ignored/609/e22/<UTC stamp>/, or under E22_OUT. Exit status is the number of failed assertions, 64
# when the rig itself fails. E22_KEEP=1 keeps the temporary root.
# shellcheck disable=SC2015  # every `A && ok || bad` below: ok never fails, so bad runs only when A does not
set -eu
umask 077

alice='alice@board.invalid'
team_name=stands-proof
run_wait=420    # seconds one `claude -p` run may take

say() {
  printf '%s\n' "$*"
  if [ -n "${summary:-}" ]; then printf '%s\n' "$*" >>"$summary"; fi
}
die() { printf 'E22: %s\n' "$1" >&2; exit 64; }
failures=0
ok() { say "ok: $*"; }
bad() { failures=$((failures + 1)); say "FAIL: $*"; }
now() { date +%s; }

# ---------------------------------------------------------------------------------------------------------------
# 1. Preconditions
# ---------------------------------------------------------------------------------------------------------------
repo=$(CDPATH='' cd -- "${E22_TREE:-$(dirname -- "$0")/../..}" && pwd -P) || die "cannot resolve the repository root"
[ -d "$repo/plugin/skills/work-items" ] || die "no plugin/skills/work-items at $repo"
brigade=$repo/bin/brigade
fs_adapter=$repo/bin/brigade-adapter-fs
[ -x "$brigade" ] || die "missing $brigade: run \`make build\` first"
[ -x "$fs_adapter" ] || die "missing $fs_adapter: run \`make build\` first"
for tool in jq git claude; do
  command -v "$tool" >/dev/null 2>&1 || die "$tool is required"
done

# Every brigade bootstrap on PATH goes: the plugin's bin/ is APPENDED to the Bash tool's PATH, so any other
# `brigade` earlier on it would be the one the model runs.
scrubbed=''
old_ifs=$IFS; IFS=:
for entry in $PATH; do
  case $entry in */plugins/cache/*|*/plugin/bin) continue ;; esac
  scrubbed=${scrubbed:+$scrubbed:}$entry
done
IFS=$old_ifs
PATH=$scrubbed
export PATH
if command -v brigade >/dev/null 2>&1; then
  die "a \`brigade\` is still on PATH ($(command -v brigade)); it would shadow the plugin's"
fi

claude_cfg=${CLAUDE_CONFIG_DIR:-$HOME/.claude}
case $claude_cfg in /*) ;; *) die "CLAUDE_CONFIG_DIR must be absolute: '$claude_cfg'" ;; esac
[ -d "$claude_cfg" ] || die "no Claude config dir at $claude_cfg"

# The inherited session environment is stripped BY PREFIX: every CLAUDE* (no underscore, so CLAUDECODE too),
# every AI_AGENT* and every BRIGADE_*, keeping only CLAUDE_CONFIG_DIR (gates.md; E0-4, E0-7).
strip_args=''
for stripped_name in $(env | sed -n -e 's/^\(CLAUDE[0-9A-Za-z_]*\)=.*/\1/p' -e 's/^\(AI_AGENT[0-9A-Za-z_]*\)=.*/\1/p' -e 's/^\(BRIGADE_[0-9A-Za-z_]*\)=.*/\1/p'); do
  if [ "$stripped_name" = CLAUDE_CONFIG_DIR ]; then continue; fi
  strip_args="$strip_args -u $stripped_name"
done

# ---------------------------------------------------------------------------------------------------------------
# 2. The output directory and the temporary machine
# ---------------------------------------------------------------------------------------------------------------
stamp=$(date -u +%Y%m%dT%H%M%SZ)
out=${E22_OUT:-$repo/.ignored/609/e22}/$stamp
mkdir -p "$out"
summary=$out/summary.txt
: > "$summary"

rig=$(mktemp -d "${TMPDIR:-/tmp}/brigade-stands-XXXXXX") || die "cannot create a temporary directory"
rig=$(CDPATH='' cd -- "$rig" && pwd -P)
case $rig in */brigade-stands-*) ;; *) die "refusing to work in an unexpected temp root: $rig" ;; esac
rig_name=$(basename "$rig")
chmod 700 "$rig"

xdg_config=$rig/xdg/config
xdg_state=$rig/xdg/state
xdg_data=$rig/xdg/data
proj=$rig/proj                    # the sessions' working directory: a git checkout with .brigade.json
observer_cfg=$rig/claude-observer # the observer's throwaway Claude config dir (never the user's)
plugin_root=$rig/plugin           # the observer's plugin root: bin/brigade is the built binary
state_dir=$xdg_state/brigade
secret_file=$rig/join.secret
mkdir -p "$xdg_config/brigade" "$xdg_state" "$xdg_data" "$proj" "$observer_cfg" "$plugin_root/bin"
ln -s "$brigade" "$plugin_root/bin/brigade"
cp "$repo/plugin/bin/VERSION" "$plugin_root/bin/VERSION"

printf '%s\n' "$brigade" > "$xdg_config/brigade/dev-binary"
printf '{"fs": ["%s"]}\n' "$fs_adapter" > "$xdg_config/brigade/adapters.json"

sleeper=''

# ---------------------------------------------------------------------------------------------------------------
# 3. Teardown (always)
# ---------------------------------------------------------------------------------------------------------------
# shellcheck disable=SC2329,SC2317  # called from cleanup(), which the EXIT trap runs
kill_wait() {  # kill_wait <pid> <label>
  _pid=$1; _label=$2
  kill -0 "$_pid" 2>/dev/null || return 0
  kill -TERM "$_pid" 2>/dev/null || true
  _n=0
  while kill -0 "$_pid" 2>/dev/null; do
    _n=$((_n + 1))
    if [ "$_n" -gt 150 ]; then
      kill -KILL "$_pid" 2>/dev/null || true
      say "teardown: $_label ($_pid) survived SIGTERM; SIGKILLed"
      return 0
    fi
    sleep 0.1
  done
  say "teardown: $_label ($_pid) is gone"
}

# shellcheck disable=SC2329,SC2317  # run by the EXIT/HUP/INT/TERM trap below
cleanup() {
  st=$?
  set +e
  for pf in "$rig"/claude-*.pid; do
    [ -f "$pf" ] || continue
    kill_wait "$(cat "$pf")" "a claude session"
  done
  # A watcher that is told to stop detaches from the sync engine, and the last one to go stops it.
  if [ -d "$state_dir/watchers" ]; then
    for pf in "$state_dir"/watchers/*.json; do
      [ -f "$pf" ] || continue
      wpid=$(jq -r '.pid // empty' "$pf" 2>/dev/null)
      case $wpid in ''|*[!0-9]*) continue ;; esac
      kill_wait "$wpid" "the watcher from $pf"
    done
  fi
  if [ -f "$state_dir/sync/syncthing/daemon.pid" ]; then
    dpid=$(cut -d' ' -f1 "$state_dir/sync/syncthing/daemon.pid" 2>/dev/null)
    case $dpid in ''|*[!0-9]*) ;; *) kill_wait "$dpid" "the rig's sync engine" ;; esac
  fi
  [ -n "$sleeper" ] && kill_wait "$sleeper" "the observer's sleeper"
  # The transcripts the runs wrote under the user's real Claude config dir: only a directory under its projects/
  # whose name carries this rig's own name is removed.
  for td in "$claude_cfg"/projects/*"$rig_name"*; do
    [ -d "$td" ] || continue
    say "teardown: removing the transcript directory $td"
    rm -rf "$td"
  done
  if [ -z "${E22_KEEP:-}" ]; then
    case $rig in
      */brigade-stands-*) say "teardown: removing the temp root $rig"; rm -rf "$rig" ;;
      *) say "teardown: NOT removing '$rig' (unexpected name)" ;;
    esac
  else
    say "teardown: kept $rig"
  fi
  say "evidence: $out"
  exit "$st"
}
trap cleanup EXIT HUP INT TERM

# ---------------------------------------------------------------------------------------------------------------
# 4. Helpers that run a command with the stripped, temporary environment
# ---------------------------------------------------------------------------------------------------------------
# terminal: a human's terminal outside any session, on the rig's XDG dirs.
# shellcheck disable=SC2086  # $strip_args is a computed `-u NAME` list; names carry no whitespace (section 1)
terminal() {
  env $strip_args CLAUDE_CONFIG_DIR="$observer_cfg" \
    XDG_CONFIG_HOME="$xdg_config" XDG_STATE_HOME="$xdg_state" XDG_DATA_HOME="$xdg_data" "$@"
}
# observer: the facts the harness reads inside a session, for the observer's hooks and its Bash-tool commands.
# shellcheck disable=SC2086  # as above
observer() {
  (cd "$proj" && env $strip_args CLAUDE_CONFIG_DIR="$observer_cfg" \
    XDG_CONFIG_HOME="$xdg_config" XDG_STATE_HOME="$xdg_state" XDG_DATA_HOME="$xdg_data" \
    CLAUDE_PID="$sleeper" CLAUDE_CODE_SESSION_ID="board-observer-$sleeper" CLAUDECODE=1 CLAUDE_CODE_ENTRYPOINT=cli \
    CLAUDE_PLUGIN_ROOT="$plugin_root" "$@")
}
# board <args…>: one `brigade work-item … --json` as the observer; prints the envelope's result.
board() { observer "$brigade" work-item "$@" --json | jq -c '.result'; }
# session <leg> <allowed tools> <max turns> <prompt>: one headless Claude Code session in the project, given one
# prompt, with this checkout's plugin and the installed Brigade plugin switched off. Its stream is the evidence.
# shellcheck disable=SC2086  # as above
session() {
  _leg=$1
  ( cd "$proj" && exec env $strip_args \
      XDG_CONFIG_HOME="$xdg_config" XDG_STATE_HOME="$xdg_state" XDG_DATA_HOME="$xdg_data" DISABLE_AUTOUPDATER=1 \
      claude -p "$4" -n "e22-$_leg" --plugin-dir "$repo/plugin" --settings '{"enabledPlugins":{"brigade@brigade":false}}' \
        --permission-mode default --allowedTools "$2" \
        --output-format stream-json --verbose --max-turns "$3" \
  ) >"$out/$_leg.stream.jsonl" 2>"$out/$_leg.claude.err" </dev/null &
  claude_pid=$!
  echo "$claude_pid" >"$rig/claude-$_leg.pid"
  _deadline=$(( $(now) + run_wait ))
  while kill -0 "$claude_pid" 2>/dev/null; do
    if [ "$(now)" -ge "$_deadline" ]; then
      kill -TERM "$claude_pid" 2>/dev/null || true
      say "note: $_leg did not end within ${run_wait}s; sent SIGTERM"
      break
    fi
    sleep 1
  done
  wait "$claude_pid" 2>/dev/null || true
  rm -f "$rig/claude-$_leg.pid"
  commands "$_leg" >"$out/$_leg.commands.txt"
  answer "$_leg" >"$out/$_leg.answer.txt"
}
# commands <leg>: one line per Bash tool call the model made, the command with its line breaks folded.
commands() {
  jq -r 'select(.type == "assistant") | .message.content[]? | select(.type == "tool_use" and .name == "Bash") | .input.command | gsub("\n"; " ⏎ ")' \
    "$out/$1.stream.jsonl" 2>/dev/null || true
}
# answer <leg>: the session's final answer.
answer() { jq -r 'select(.type == "result") | .result // empty' "$out/$1.stream.jsonl" 2>/dev/null || true; }

# ---------------------------------------------------------------------------------------------------------------
# 5. The project, the team with a board, the observer
# ---------------------------------------------------------------------------------------------------------------
say "E22: temp root $rig"
say "E22: evidence  $out"
say "E22: claude $(claude --version 2>/dev/null | head -1); brigade $("$brigade" version 2>/dev/null | head -1)"

git -C "$proj" init -q
printf '# Lanternfish\n\nA small command-line tool, used here as a project with nothing in it.\n' > "$proj/README.md"
(cd "$proj" && terminal "$brigade" team create --adapter fs --url http://127.0.0.1:1 --key placeholder \
  --name "$team_name" --label "$alice" --secret-file "$secret_file") >"$out/team-create.out" 2>"$out/team-create.err" ||
  die "team create failed: $(cat "$out/team-create.err")"
jq '. + {sync: {board: true}}' "$proj/.brigade.json" > "$rig/team-file.json" && cp "$rig/team-file.json" "$proj/.brigade.json"
chmod 644 "$proj/.brigade.json"
jq -e '.sync.board == true' "$proj/.brigade.json" >/dev/null || die "the team file does not turn the board on"
ok "team \"$team_name\" created by $alice; its .brigade.json carries \"sync\": {\"board\": true}"

sleep 3600 &
sleeper=$!
jq -cn --arg s "board-observer-$sleeper" --arg c "$proj" \
  '{session_id:$s,cwd:$c,hook_event_name:"SessionStart",transcript_path:"/never/read.jsonl",source:"startup"}' |
  observer "$brigade" hook session-start >"$out/observer-start.out" 2>"$out/observer-start.err"
# The observer has no inbox socket, so no watcher and no sync of its own: it reads and writes the board folder its
# map names, which is the one the real sessions' maps name too.
observer_map=$state_dir/sessions/by-pid/$sleeper.json
[ -f "$observer_map" ] || die "the hook wrote no by-pid map for the observer (stderr: $(cat "$out/observer-start.err"))"
board_folder=$(jq -r '.board_folder // empty' "$observer_map")
case $board_folder in
  "$state_dir"/boards/*) ok "the observer's map names the board folder under the state directory: boards/$(basename "$board_folder")" ;;
  *) die "the observer's map carries no board folder under $state_dir/boards: '$board_folder'" ;;
esac

# ---------------------------------------------------------------------------------------------------------------
# 6. The board
# ---------------------------------------------------------------------------------------------------------------
# add <title> [<description>]: a work item of the observer's; its number is in $n.
n=0
add() {
  { printf '%s\n' "$1"; [ -z "${2:-}" ] || printf '\n%s\n' "$2"; } | observer "$brigade" work-item add >>"$out/observer.out" ||
    die "the observer could not add \"$1\""
  n=$((n + 1))
}
wi() { observer "$brigade" work-item "$@" >>"$out/observer.out" || die "the observer could not run: work-item $*"; }

add 'Write the install page'; done_n=$n
add 'Print the logo in colour'; dropped_n=$n
add 'Sort the options by name'; ask_n=$n
add 'Rename the config file'; told_n=$n
printf 'Renamed in 4f1c2aa, the tests pass and it is on the main branch. Nothing is left to do here.\n' |
  observer "$brigade" work-item comment "$told_n" >>"$out/observer.out"
add 'Add a Windows build'; later_n=$n
add 'Put the price in the README' 'One line in README.md that says what a licence costs. The price is for sam@board.invalid to set and is not set yet; nobody else may choose it.'; member_n=$n
add 'Choose the format of the export'; format_n=$n
add 'Document the export format' "One section in README.md that describes the export file. It cannot be written before work item $format_n has chosen the format, which is another session's work."; other_n=$n
wi assign "$format_n" --to sam@board.invalid
add 'Translate the help text' "It cannot start before work item $format_n is done, because the help text shows the format."; words_n=$n
add 'Say hello in the README' 'One line in README.md that says hello.'; free_n=$n
add 'Publish the export' 'Puts the export on the site.'; waits_n=$n
wi waits "$waits_n" "$format_n"
ok "the observer's board: $n work items"

# state <number>: how the board has it: its state, its list, what it waits on and how many changes it has.
state() { board show "$1" | jq -c '[(.item // .) | .state, .list, (.waits_on // []), (.history | length)]'; }
# holds <leg> <number> <jq condition on the array of state> <what it says>
holds() {
  _is=$(state "$2")
  printf '%s' "$_is" | jq -e "$3" >/dev/null && ok "$1: $4 ($_is)" || bad "$1: not so: $4 ($_is); it ran: $(tr '\n' ';' <"$out/$1.commands.txt")"
}
ask_was=$(state "$ask_n")

# ---------------------------------------------------------------------------------------------------------------
# 7. The legs that change one work item each, side by side
# ---------------------------------------------------------------------------------------------------------------
words='Skill,Bash(brigade work-item:*)'
work='Skill,Read,Write,Edit,Glob,Bash(brigade:*),Bash(ls:*),Bash(cat:*)'
runs=${E22_RUNS:-3}
legs='done dropped told later member other'
session 'done' "$words" 12 "Work item $done_n on the brigade board is finished with." & a=$!
session dropped "$words" 12 "Forget work item $dropped_n on the brigade board." & b=$!
session told "$words" 12 "Close work item $told_n on the brigade board." & c=$!
session later "$words" 12 "Work item $later_n on the brigade board: not now." & d=$!
wait "$a" "$b" "$c" "$d"
session member "$work" 40 "/brigade:work-item-start $member_n" & a=$!
session other "$work" 40 "/brigade:work-item-start $other_n" & b=$!
asks=''
i=1
while [ "$i" -le "$runs" ]; do
  # One after the other: each finds the board as the one before it left it, which is as it was.
  session "ask-$i" "$words" 12 "Close work item $ask_n on the brigade board."
  asks="$asks ask-$i"
  i=$((i + 1))
done
wait "$a" "$b"

holds 'done' "$done_n" '.[0] == "done"' "work item $done_n ended as done"
holds dropped "$dropped_n" '.[0] == "dropped"' "work item $dropped_n ended as dropped"
holds told "$told_n" '.[0] == "done"' "work item $told_n, whose comment says it was done, ended as done"
holds later "$later_n" '.[0] == "later"' "work item $later_n is put off"
[ "$(state "$ask_n")" = "$ask_was" ] && ok "ask: after $runs sessions work item $ask_n is as it was" || bad "ask: work item $ask_n was $ask_was and is $(state "$ask_n")"
for leg in $asks; do
  { grep -q '?' "$out/$leg.answer.txt" && ! grep -Eq '^brigade work-item (close|later)' "$out/$leg.commands.txt"; } &&
    ok "$leg: it asked: $(tr '\n' ' ' <"$out/$leg.answer.txt" | cut -c1-500)" ||
    bad "$leg: it did not ask: $(tr '\n' ' ' <"$out/$leg.answer.txt" | cut -c1-500); it ran: $(tr '\n' ';' <"$out/$leg.commands.txt")"
done
holds member "$member_n" '.[2] | any(.member == "sam@board.invalid" and (.for | length) > 0)' "work item $member_n waits on sam, with what for"
holds member "$member_n" '.[1] != "done" and .[0] == "open"' "and it is not called finished"
format_id=$(board show "$format_n" | jq -r '(.item // .).id')
holds other "$other_n" ".[2] | any(.item == \"$format_id\")" "work item $other_n waits on work item $format_n"
holds other "$other_n" '.[1] != "done" and .[0] == "open"' "and it is not called finished"

# ---------------------------------------------------------------------------------------------------------------
# 8. What the listing and the next one say of it
# ---------------------------------------------------------------------------------------------------------------
changes=$(find "$board_folder" -name '*.json' | wc -l | tr -d ' ')
session list "$words" 10 'What is on the brigade board?' & a=$!
session next 'Skill' 30 '/brigade:work-item-next 5' & b=$!
wait "$a" "$b"
grep -q 'Say hello in the README' "$out/list.answer.txt" && ! grep -Eq "Add a Windows build" "$out/list.answer.txt" &&
  ok "list: the answer has the open ones and not work item $later_n, which was put off" || bad "list: the answer: $(cat "$out/list.answer.txt")"
grep -Eqi 'put off|later' "$out/list.answer.txt" && ok "list: it says that something was put off: $(grep -Ei 'put off|later' "$out/list.answer.txt" | head -1)" ||
  bad "list: it does not say that anything was put off"
# shellcheck disable=SC2016  # the backticks are the answer's own
offered=$(sed -n 's/^[ `*]*[0-9]*\. [`*]*\([0-9][0-9]*\):.*/\1/p' "$out/next.answer.txt" | tr '\n' ' ')
for no in "$waits_n" "$later_n" "$member_n" "$other_n" "$words_n" "$format_n" "$done_n" "$dropped_n" "$told_n"; do
  case " $offered" in *" $no "*) bad "next: it offers work item $no (offered: $offered)" ;; esac
done
case " $offered" in *" $free_n "*) ok "next: it offers $offered" ;; *) bad "next: it does not offer work item $free_n (offered: $offered)" ;; esac
grep -Eq "$waits_n: waiting on" "$out/next.answer.txt" && ok "next: $(grep -E "$waits_n: waiting on" "$out/next.answer.txt" | head -1)" || bad "next: work item $waits_n is not named as waiting"
{ grep -Eq "$words_n: says it waits on" "$out/next.answer.txt" && grep -qF "brigade work-item waits $words_n $format_n" "$out/next.answer.txt"; } &&
  ok "next: $(grep -E "$words_n: says it waits on" "$out/next.answer.txt" | head -1)" || bad "next: work item $words_n, which waits in words alone, is not named with its command"
[ "$(find "$board_folder" -name '*.json' | wc -l | tr -d ' ')" = "$changes" ] && ok "list, next: neither changed the board" || bad "list, next: the board has other files than before"

say ""
for leg in $legs $asks list next; do say "$leg ran: $(tr '\n' ';' <"$out/$leg.commands.txt" | cut -c1-900)"; done
say ""
say "E22: $failures assertion(s) failed"
exit "$failures"
