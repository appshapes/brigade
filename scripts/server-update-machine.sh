#!/bin/sh
# usage: sh server-update-machine.sh look|update|back <version, or -> <key=value>…
#
# The part of scripts/server-update.sh that runs on the server's machine (work item 746): nobody runs it by hand. `look`
# changes nothing. `update` and `back` run as a systemd unit of their own, so that a lost connection leaves no server
# stopped, and write to <dir>/log, whose last line is `result:`.
#
# Everything that can be refused is refused before the stop. From the stop on no signal ends it but a kill, and no
# failed step does: what fails leads to the version that ran before. The files on the work items, `files` in the data
# directory, can be many and never change: they are in no copy here, and go along when two directories change places. Nothing is removed: a binary, a copy or a directory
# that is no longer used keeps its place under a name that says so.
#
# POSIX sh, `shellcheck -s sh` clean.
set -eu
umask 077

verb=${1:-}
want=${2:-}
if [ $# -lt 2 ]; then echo "usage: server-update-machine.sh look|update|back <version> <key=value>…" >&2; exit 2; fi
shift 2
units=system unit='' binary='' data='' backups='' also='' listen='' dir='' with_copy=no wait=30 word=''
for pair in "$@"; do
	value=${pair#*=}
	case $pair in
	units=*) units=$value ;;
	unit=*) unit=$value ;;
	binary=*) binary=$value ;;
	data=*) data=$value ;;
	backups=*) backups=$value ;;
	also=*) also=$value ;;
	listen=*) listen=$value ;;
	dir=*) dir=$value ;;
	with_copy=*) with_copy=$value ;;
	wait=*) wait=$value ;;
	word=*) word=$value ;;
	*) echo "server-update: unknown setting ${pair%%=*}" >&2; exit 2 ;;
	esac
done
case $listen in *://*) ;; *) listen=http://$listen ;; esac

say() { echo "update: $*"; }
no() { say "$*; nothing was stopped"; exit 1; }
unit() { if [ "$units" = user ]; then systemctl --user "$1" "$unit"; else systemctl "$1" "$unit"; fi; }
version_of() { "$1" --version 2>/dev/null | sed -n '1s/^brigade-server //p'; }
# running: what the server says it is. It is asked on its own machine, so a certificate of its own is no matter.
running() {
	curl -q -fsSk -m 3 -X POST -H 'content-type: application/json' -d '{}' "$listen/v1/info" 2>/dev/null |
		sed -n 's/.*"server":{[^}]*"version":"\([^"]*\)".*/\1/p'
}
answers() {
	tries=0
	while [ "$tries" -lt "$wait" ]; do
		if [ "$(running)" = "$1" ]; then say "answers as $1"; return 0; fi
		tries=$((tries + 1))
		sleep 1
	done
	say "does not answer as $1"
	return 1
}
free() { df -Pk "$1" 2>/dev/null | awk 'NR == 2 {print $4}'; }

parent=$(dirname "$data")
name=$(basename "$data")
last=$backups/last-update
here=$(version_of "$binary") || here=
now=$(running) || now=

if [ "$verb" = look ]; then
	echo "machine: $(uname -m)"
	echo "installed: ${here:-nothing that says its version at $binary}"
	echo "answers: ${now:-nothing at $listen}"
	echo "data: $(du -sk "$data" 2>/dev/null | cut -f1) KB, free for a copy: $(free "$backups") KB"
	for kept in "$binary"-[0-9]*; do [ ! -x "$kept" ] || echo "kept: $(version_of "$kept")"; done
	[ ! -s "$last" ] || sed 's/^/last update: /' "$last"
	exit 0
fi

exec >"$dir/log" 2>&1
trap 'echo "result: refused"' EXIT
trap 'exit 1' HUP INT TERM
exec 9>"$backups/update.lock"
flock -n 9 || no "another update is under way"
here=$(version_of "$binary") || here=
now=$(running) || now=
stamp=$(date -u +%Y-%m-%dT%H%M%SZ)
fresh=$data.unpacked-$stamp
copy=$backups/before-$verb-to-$want-$stamp.tar.gz

# unpack <copy>: the data directory that is in it, whole, at $fresh/$name; never into the live one.
unpack() { mkdir "$fresh" && tar -xpzf "$1" -C "$fresh" "$name" && [ -n "$(ls -A "$fresh/$name")" ]; }

[ -n "$here" ] || no "the installed binary does not say its version"
if [ -n "$word" ] && grep -q "on the word of $word\$" "$last" 2>/dev/null; then no "the decision $word was used already: each time wants one of its own"; fi
[ "$want" != "$here" ] || no "$want is installed already"
case $verb in
update)
	new=$dir/brigade-server
	[ "$now" = "$here" ] || no "the installed binary is $here and the server answers as ${now:-nothing}"
	;;
back)
	# A server that is down is a reason to go back.
	new=$binary-$want
	[ -z "$now" ] || [ "$now" = "$here" ] || no "the installed binary is $here and the server answers as $now"
	if [ -z "$now" ] && unit is-active >/dev/null 2>&1; then
		no "$unit runs and nothing answers at $listen: put listen= right, or stop the server first when it hangs"
	fi
	;;
*) no "there is no $verb" ;;
esac
[ "$(version_of "$new")" = "$want" ] || no "$new does not say that it is $want"
if [ ! -d "$data" ] || [ -L "$data" ]; then no "$data is not a directory itself: name the one it leads to"; fi
[ "$(df -Pk "$data" | awk 'NR == 2 {print $NF}')" != "$(cd "$data" && pwd -P)" ] || no "$data is a disk's own directory, which cannot be put aside: use one inside it"
if [ -d "$data/files" ] && [ ! -L "$data/files" ] && [ "$(df -Pk "$data/files" | awk 'NR == 2 {print $NF}')" != "$(df -Pk "$data" | awk 'NR == 2 {print $NF}')" ]; then
	no "$data/files is on another disk than $data, and could not go along: put that disk elsewhere and name the folder on it with --files"
fi
used=$(du -sk "$data" | cut -f1)
[ ! -d "$data/files" ] || used=$((used - $(du -sk "$data/files" | cut -f1)))
# What a server with a bucket has at hand of it, which it fetches again.
[ ! -d "$data/file-state/near" ] || used=$((used - $(du -sk "$data/file-state/near" | cut -f1)))
for disk in "$backups" "$parent"; do
	[ "$(free "$disk")" -gt $((used * 3)) ] || no "$disk has $(free "$disk") KB free, and the data directory takes $used KB"
done
set -- --exclude="$name/files" --exclude="$name/file-state/near" -C "$parent" "$name"
[ -z "$also" ] || set -- "$@" -C /
for file in $(echo "$also" | tr ',' ' '); do
	[ -f "$file" ] || no "$file, which also= names, is not a file there"
	set -- "$@" "${file#/}"
done
if [ "$with_copy" = yes ]; then
	earlier=$(sed -n "s/^$want to $here, copy //p" "$last" 2>/dev/null | tail -n 1)
	if [ -z "$earlier" ] || [ ! -s "$earlier" ]; then no "there is no copy from the update of $want to $here"; fi
	unpack "$earlier" || no "the copy $earlier does not unpack"
fi
cp -p "$binary" "$binary-$here.new"
mv "$binary-$here.new" "$binary-$here"
# Before the stop, so that a yes is used up by a try that goes back or is cut off too.
[ -z "$word" ] || echo "stopping $here for $want, on the word of $word" >>"$last"

# From here on every step says itself what follows when it fails.
set +e
trap '' HUP INT TERM

end() { trap - EXIT; echo "result: $1"; exit "$2"; }
# begin: a start that systemd does not refuse because the version before it failed too often.
begin() { unit reset-failed 2>/dev/null; unit start; }
# place <from>: the server's binary, there whole or not at all.
place() { install -m 755 "$1" "$binary.new" && mv "$binary.new" "$binary"; }
# swap <the directory to put in place> <name for the live one>: both, or neither, and the files with them. The binary is
# away meanwhile, so that a machine which starts again between the renames starts no server on half of it; place follows.
swap() {
	if [ -e "$binary" ]; then mv "$binary" "$binary.away" || return 1; fi
	mv "$data" "$2" || return 1
	if mv "$1" "$data"; then
		# A link can lead to a disk that is not there now.
		[ -e "$2/files" ] || [ -L "$2/files" ] || return 0
		# A copy that another way than this one made can have files of its own, which are the older ones.
		[ ! -e "$data/files" ] || mv "$data/files" "$data.files-of-the-copy-$stamp"
		if [ ! -e "$data/files" ] && mv "$2/files" "$data/files"; then return 0; fi
		if ! mv "$data" "$1"; then
			say "$data is not the directory that was live: that one is $2"
			lost
		fi
	fi
	mv "$2" "$data"
	return 1
}
# shellcheck disable=SC2317,SC2329  # go_back calls it
lost() {
	say "no server answers. The data directory, what was put beside it, and the copy:"
	ls -d "$data"* "$copy"
	end down 1
}
aside=
# shellcheck disable=SC2317,SC2329  # the trap below calls it
go_back() {
	trap - EXIT
	say "starting $here again, on the directory it had"
	unit stop
	if [ -n "$aside" ]; then
		swap "$aside" "$data.not-used-$stamp" || say "$aside could not be put back"
	fi
	# Without its directory a server would start as a new, empty one.
	if [ ! -d "$data" ] || ! place "$binary-$here"; then
		say "$here could not be put in place: it is at $binary-$here, and its directory belongs at $data"
		lost
	fi
	begin
	if answers "$here"; then end "kept $here" 1; fi
	if [ "$verb" = update ] && [ -s "$copy" ]; then
		# The new server wrote something that the old one cannot read.
		say "starting $here on the copy"
		unit stop
		if ! unpack "$copy" || ! swap "$fresh/$name" "$data.written-by-$want-$stamp"; then
			say "the copy could not be put in place; the directory is as $want left it"
			lost
		fi
		if place "$binary-$here" && begin && answers "$here"; then end "kept $here" 1; fi
	fi
	lost
}
trap go_back EXIT

unit stop || exit 1
say "stopped at $(date -u +%H:%M:%S)"
if ! tar --sparse -czf "$copy.part" "$@" || ! gzip -t "$copy.part" || ! mv "$copy.part" "$copy"; then
	say "the copy could not be made"
	exit 1
fi
say "copy $copy, $(wc -c <"$copy" | tr -d ' ') bytes, read whole"
if [ "$with_copy" = yes ]; then
	swap "$fresh/$name" "$data.written-by-$here-$stamp" || exit 1
	aside=$data.written-by-$here-$stamp
	say "the directory is the copy's; what $here wrote is at $aside"
fi
place "$new" || exit 1
begin
answers "$want" || exit 1
echo "$here to $want, copy $copy" >>"$last"
end "done $want" 0
