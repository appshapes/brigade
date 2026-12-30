#!/bin/sh
# usage: scripts/server-update.sh check [<version>]
#        scripts/server-update.sh update <version> [<place> <decision>]
#        scripts/server-update.sh back <version> [with-copy] [<place> <decision>]
#
# Update a Brigade server on a Linux machine with systemd, or go back (work item 746). `check` changes nothing. `update`
# takes the release's file, holds its checksum, copies the data directory with the server stopped, runs the new version
# and puts the old one back when the new one does not answer. `back` goes to the version before, on the directory as it
# is, or with `with-copy` on the copy that the update made, which loses what was written since.
#
# Which server is in a file that the operator keeps outside the repository: $BRIGADE_SERVER_TARGET, or
# ~/.config/brigade/server-target. docs/project-owner/server/keep-the-server.md has its lines. When its owner_word names
# a person, `update` and `back` want the decision on the board that holds that person's yes for that version.
#
# POSIX sh, `shellcheck -s sh` clean.
set -eu

die() { printf 'server-update: %s\n' "$1" >&2; exit 1; }
usage() { sed -n '2,4s/^# *//p' "$0" >&2; exit 2; }

here=$(cd "$(dirname "$0")" && pwd)
machine=$here/server-update-machine.sh
target=${BRIGADE_SERVER_TARGET:-$HOME/.config/brigade/server-target}
releases=${BRIGADE_RELEASES:-https://github.com/appshapes/brigade/releases/download}

verb=${1:-}
version=${2:-}
case $verb in
check) [ $# -le 2 ] || usage ;;
update | back) [ $# -ge 2 ] || usage; shift 2 ;;
*) usage ;;
esac
case $version in *[!0-9.]*) die "$version is not a release's version" ;; esac

[ -f "$target" ] || die "there is no $target: write it as docs/project-owner/server/keep-the-server.md says"
# A line that is mistyped would otherwise leave out what it asks for, the owner's word among it.
odd=$(grep -vE '^[[:space:]]*(#.*)?$|^(reach|public|units|unit|listen|wait|binary|data|backups|also|owner_word|name)=' "$target") || odd=
[ -z "$odd" ] || die "$target has a line that is none of its own: \"$(printf '%s\n' "$odd" | sed 's/=.*//;1q')\""
of() { sed -n "s/^$1=//p" "$target" | tail -n 1; }
reach=$(of reach)
public=$(of public)
units=$(of units)
unit=$(of unit)
listen=$(of listen)
wait=$(of wait)
[ -n "$reach" ] || die "$target has no line reach="
[ -n "$units" ] || units=system
settings="units=$units unit=${unit:-brigade-server.service} listen=${listen:-127.0.0.1:8750} wait=${wait:-30}"
for key in binary data backups; do
	value=$(of "$key")
	case $value in */ | */../* | */./* | *//*) die "$target: $key= is a plain path, with no / at its end" ;; /*) ;; *) die "$target: $key= has to be a whole path" ;; esac
	settings="$settings $key=$value"
done
settings="$settings also=$(of also)"
# They reach the machine through ssh, which hands them to a shell there.
case $settings in *[!A-Za-z0-9._/,@:=\ -]*) die "$target: a value has a character that is not allowed" ;; esac
case ${wait:-30} in *[!0-9]*) die "$target: wait= is a number of seconds" ;; esac
case $units in system) as='sudo -n' ;; user) as='' ;; *) die "$target: units= is system or user" ;; esac
if [ "$reach" = here ] && [ "$(id -u)" = 0 ]; then as=''; fi

# on <word>…: a command on the server's machine, with this one's standard input.
# shellcheck disable=SC2086,SC2029  # the ssh arguments and sudo are split on purpose, and the words are meant to be this side's
on() { if [ "$reach" = here ]; then $as "$@"; else ssh $reach $as "$@"; fi; }
# shellcheck disable=SC2086  # the settings are words without spaces
look() { on sh -s -- look - $settings <"$machine"; }

if [ "$verb" = check ]; then
	seen=$(look)
	printf '%s\n' "$seen"
	[ -z "$public" ] || printf 'from outside: %s\n' "$(curl -q -fsS -m 10 -X POST -H 'content-type: application/json' -d '{}' "$public/v1/info" 2>/dev/null | sed -n 's/.*"server":{[^}]*"version":"\([^"]*\)".*/\1/p' | grep . || echo "no answer at $public")"
	[ -n "$version" ] || exit 0
	if curl -q -fsSL -m 30 -o /dev/null "$releases/v$version/checksums.txt"; then echo "release: $version is out"; else echo "release: $version is not out"; fi
	was=$(printf '%s\n' "$seen" | sed -n 's/^installed: \([0-9.]*\)$/\1/p')
	echo "what the versions after ${was:-this one} ask of whoever runs a server, the newest first:"
	known=1
	grep -qF "## [$version]" "$here/../CHANGELOG.md" "$here/../server/CHANGELOG.md" || { known=0; echo "  this checkout does not know $version: read the release's page as well"; }
	# Up to 0.19.0 the server had numbers and a changelog of its own; the other one's versions before 0.74.0 are the plugin's.
	awk -v was="${was:-0.0.0}" -v to="$version" -v known="$known" '
		function number(v, p) { split(v, p, "."); return p[1] * 1000000 + p[2] * 1000 + p[3] }
		function tell() {
			if (on && said == "") without = without (without == "" ? "" : ", ") v
			else if (on && said !~ /^nothing(; the server did not change[^\n]*|\.)$/) { print "  " v ": " said; any = 1 }
			said = ""
		}
		/^## \[/ { tell(); v = $2; gsub(/[^0-9.]/, "", v); its = FILENAME ~ /server\/CHANGELOG/ || number(v) >= number("0.74.0"); on = its && number(v) > number(was) && number(v) <= number(to); p = 0; next }
		on && /^- \*\*Project Owner:\*\*/ { p = 1; said = $0; sub(/^- \*\*Project Owner:\*\* */, "", said); next }
		on && p && /^  / { said = said "\n  " $0; next }
		NF { p = 0 }
		END {
			tell()
			if (without != "") print "  " without ": from before this was written down for each version; server/CHANGELOG.md has what they changed"
			else if (!any && known) print "  nothing"
		}' "$here/../CHANGELOG.md" "$here/../server/CHANGELOG.md"
	echo "of going back, from docs/project-owner/server/keep-the-server.md:"
	awk -v was="${was:-0.0.0}" -v to="$version" '
		function number(v, p) { split(v, p, "."); return p[1] * 1000000 + p[2] * 1000 + p[3] }
		/^## / { on = 0 }
		/^From [0-9]+\.[0-9]+\.[0-9]+:/ { v = $2; sub(":", "", v); on = number(v) > number(was) && number(v) <= number(to) }
		on' "$here/../docs/project-owner/server/keep-the-server.md" | grep . || echo "  nothing is written there of a version after ${was:-this one} up to $version"
	exit 0
fi

with_copy=no
if [ "$verb" = back ] && [ "${1:-}" = with-copy ]; then with_copy=yes; shift; fi
owner=$(of owner_word)
if [ -z "$owner" ] && grep -q '^owner_word=' "$target"; then die "$target: owner_word= names nobody"; fi
if [ -n "$owner" ]; then
	command -v jq >/dev/null 2>&1 || die "reading $owner's word needs jq"
	server=$(of name)
	[ -n "$server" ] || die "$target: owner_word= wants name= too, what the owner calls this server"
	case $verb-$with_copy in
	update-*) asks="Update $server to $version?" ;;
	back-no) asks="Go back to $version on $server?" ;;
	*) asks="Go back to $version on $server, with the copy?" ;;
	esac
	ask="ask $owner on the board, word for word, with the options Yes and No: $asks"
	[ $# = 2 ] || die "this server is updated on $owner's word: name the decision that holds it, <place> <decision>. For a new one, $ask"
	thread=$(brigade decision show "$1" "$2" --json) || die "the decision $2 on $1 was not read. For a new one, $ask"
	# What stands now, and nothing that was replaced, taken back or withdrawn: one answer, that person's, which is yes and
	# nothing more, to exactly this question. The day it was given does not matter: a yes given ahead waits for the checks
	# below, that the release is out and that the server answers. A yes with a condition is for a session to read and to ask again.
	word=$(printf '%s\n' "$thread" | jq -r --arg owner "$owner" --arg asks "$asks" '
		def plain: test("^\\s*yes[.!]?(\\s*\\(recommended\\))?\\s*$"; "i");
		[.result.decisions[].decision] as $all
		| ([$all[] | .question // empty][0] // "" | gsub("\\s+"; " ") | sub("^ "; "") | sub(" $"; "")) as $question
		| [$all[] | select(.reads == "stands" and (.kind == "answer" or .kind == "decision"))] as $now
		| ($now[0] // {}) as $one
		| ([$one.options[]? | select(.chosen) | .text] + [$one.answer // empty]) as $said
		| if ($now | length) != 1 then "no: it has no one answer that stands"
		  elif $one.by_session or ($one.given_by // "") != $owner then "no: \($owner) did not say it"
		  elif $question != $asks then "no: its question is \"\($question)\""
		  elif ($said | length) == 0 or ($said | all(plain) | not) then "no: the answer has to be yes and nothing more, and it is: \($said | join(" / "))"
		  elif ([$one.options[]? | select(.chosen | not) | .text | select(plain)] | length) > 0 then "no: it turns a yes down as well"
		  else "yes: \($one.version) \($question) \($said[0])" end') || die "the decision $2 on $1 could not be read"
	case $word in "yes: "*) ;; *) die "the decision $2 on $1 does not allow this, ${word:-no: it is empty}. For a new one, $ask" ;; esac
	word=${word#yes: }
	# The machine writes it down before it stops the server, and takes no decision a second time.
	settings="$settings word=${word%% *}"
	printf 'server-update: %s, %s on %s: %s\n' "$owner" "$2" "$1" "${word#* }"
elif [ $# != 0 ]; then usage; fi

seen=$(look)
printf '%s\n' "$seen"
was=$(printf '%s\n' "$seen" | sed -n 's/^answers: //p')
[ "$was" != "$version" ] || die "the server answers as $version already"
dir=$(of backups)/$verb-to-$version-$(date -u +%Y%m%dT%H%M%SZ)-$$
on mkdir -m 700 "$dir" </dev/null
on dd of="$dir/machine.sh" status=none <"$machine"

if [ "$verb" = update ]; then
	case $(printf '%s\n' "$seen" | sed -n 's/^machine: //p') in
	x86_64) arch=amd64 ;;
	aarch64) arch=arm64 ;;
	*) die "there is no release for this machine" ;;
	esac
	file=brigade-server_${version}_linux_$arch
	work=$(mktemp -d)
	curl -q -fsSL -m 60 -o "$work/checksums.txt" "$releases/v$version/checksums.txt" || die "the release $version is not out"
	curl -q -fsSL -m 600 -o "$work/$file" "$releases/v$version/$file" || die "the release $version has no $file"
	sum=$(awk -v f="$file" '$2 == f {print $1}' "$work/checksums.txt")
	[ -n "$sum" ] || die "the checksums of $version do not name $file"
	if command -v sha256sum >/dev/null 2>&1; then got=$(sha256sum "$work/$file"); else got=$(shasum -a 256 "$work/$file"); fi
	[ "${got%% *}" = "$sum" ] || die "$file is not the file that the release's checksums name"
	on dd of="$dir/brigade-server" bs=1M status=none <"$work/$file"
	there=$(on sha256sum "$dir/brigade-server" </dev/null)
	[ "${there%% *}" = "$sum" ] || die "$file did not arrive whole"
	on chmod 700 "$dir/brigade-server" </dev/null
	echo "server-update: $file is there, its checksum held"
fi

scope=
[ "$units" = system ] || scope=--user
# shellcheck disable=SC2086  # an option or none, and words without spaces
on systemd-run $scope --quiet --collect --property=TimeoutStopSec=600 --unit="brigade-$(basename "$dir" | tr '[:upper:]' '[:lower:]')" \
	sh "$dir/machine.sh" "$verb" "$version" $settings "dir=$dir" "with_copy=$with_copy" </dev/null

# The unit goes on without this connection; a poll that fails is asked again.
tries=0
log=
while [ "$tries" -lt $((300 + ${wait:-30} * 2)) ]; do
	log=$(on cat "$dir/log" </dev/null 2>/dev/null) || log=
	case $log in *result:\ *) break ;; esac
	tries=$((tries + 1))
	sleep 2
done
printf '%s\n' "$log"
case $log in
*"result: done $version"*) ;;
*"result: kept "*) die "the server did not go to $version; it runs what it ran before. The lines above and its journal say why" ;;
*"result: refused"*) die "nothing was changed" ;;
*"result: down"*) die "NO SERVER ANSWERS THERE. $dir/log and the unit's journal say why; nothing was removed" ;;
*) die "no result after more than ten minutes: read $dir/log there before anything else is done, because it may still be at work" ;;
esac
if [ -n "$public" ]; then
	got=$(curl -q -fsS -m 20 -X POST -H 'content-type: application/json' -d '{}' "$public/v1/info" | sed -n 's/.*"server":{[^}]*"version":"\([^"]*\)".*/\1/p') || got=
	[ "$got" = "$version" ] || die "it runs $version there, and $public answers ${got:-nothing}: look at what stands in front of it"
	echo "server-update: $public answers as $version"
fi
echo "server-update: done. Look at the app and send a message through it, then write the version into your notes"
