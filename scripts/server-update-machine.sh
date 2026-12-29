#!/bin/sh
# usage: sh server-update-machine.sh look|update|back <version, or -> <key=value>…
#
# The part of scripts/server-update.sh that runs on the server's machine (work item 746): nobody runs it by hand. `look`
# changes nothing. `update` and `back` run as a systemd unit of their own, so that a lost connection leaves no server
# stopped, and write to <dir>/log, whose last line is `result:`. Whatever fails after the stop, a server is started again.
# Nothing is removed: a binary, a copy or a directory that is no longer used keeps its place under a name that says so.
#
# POSIX sh, `shellcheck -s sh` clean.
set -eu
umask 077

verb=${1:-}
want=${2:-}
if [ $# -lt 2 ]; then echo "usage: server-update-machine.sh look|update|back <version> <key=value>…" >&2; exit 2; fi
shift 2
units=system unit='' binary='' data='' backups='' also='' listen=127.0.0.1:8750 dir='' with_copy=no wait=30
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
	*) echo "server-update: unknown setting ${pair%%=*}" >&2; exit 2 ;;
	esac
done

say() { echo "update: $*"; }
no() { say "$*; nothing was stopped"; echo "result: refused"; exit 1; }
unit() { if [ "$units" = user ]; then systemctl --user "$1" "$unit"; else systemctl "$1" "$unit"; fi; }
# begin: a start that systemd does not refuse because the version before it failed too often.
begin() { unit reset-failed 2>/dev/null || true; unit start; }
version_of() { "$1" --version 2>/dev/null | sed -n '1s/^brigade-server //p'; }
running() {
	curl -fsS -m 3 -X POST -H 'content-type: application/json' -d '{}' "http://$listen/v1/info" 2>/dev/null |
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
# place <from>: the server's binary, there whole or not at all.
place() { install -m 755 "$1" "$binary.new" && mv "$binary.new" "$binary"; }
# unpack <copy>: the data directory that is in it, with its owner and modes.
unpack() { tar -xpzf "$1" -C "$(dirname "$data")" "$(basename "$data")"; }
# keep <version>: the installed binary, under its version's name.
keep() { cp -p "$binary" "$binary-$1.new" && mv "$binary-$1.new" "$binary-$1"; }

here=$(version_of "$binary") || here=
now=$(running) || now=
last=$backups/last-update

if [ "$verb" = look ]; then
	echo "machine: $(uname -m)"
	echo "installed: ${here:-nothing that says its version at $binary}"
	echo "answers: ${now:-nothing at $listen}"
	echo "data: $(du -sk "$data" 2>/dev/null | cut -f1) KB, free for a copy: $(df -Pk "$backups" 2>/dev/null | awk 'NR==2 {print $4}') KB"
	for kept in "$binary"-[0-9]*; do [ ! -x "$kept" ] || echo "kept: $(version_of "$kept")"; done
	[ ! -s "$last" ] || sed 's/^/last update: /' "$last"
	exit 0
fi

exec >"$dir/log" 2>&1
stamp=$(date -u +%Y-%m-%dT%H%M%SZ)
aside=$data.written-by-$here-$stamp

# Before anything is stopped.
[ -n "$here" ] || no "the installed binary does not say its version"
[ "$now" = "$here" ] || no "the installed binary is $here and the server answers as ${now:-nothing}"
[ "$want" != "$here" ] || no "the server is on $want already"
case $verb in
update) new=$dir/brigade-server ;;
back) new=$binary-$want ;;
*) no "there is no $verb" ;;
esac
[ "$(version_of "$new")" = "$want" ] || no "$new does not say that it is $want"
used=$(du -sk "$data" | cut -f1)
free=$(df -Pk "$backups" | awk 'NR==2 {print $4}')
[ "$free" -gt $((used * 2)) ] || no "$backups has $free KB free, and the data directory takes $used KB"
earlier=
if [ "$with_copy" = yes ]; then
	earlier=$(sed -n "s/^$want to $here, copy //p" "$last" 2>/dev/null | tail -n 1)
	if [ -z "$earlier" ] || [ ! -s "$earlier" ]; then no "there is no copy from the update of $want to $here"; fi
	gzip -t "$earlier" || no "the copy $earlier is not whole"
fi
keep "$here"

# state: up (nothing to mend), down (stopped; the binary may be either one's).
state=up
moved=no
# restore: the server that ran before, on the directory that it had.
restore() {
	unit stop || true
	if [ "$moved" = yes ]; then
		[ ! -e "$data" ] || mv "$data" "$data.not-used-$stamp"
		mv "$aside" "$data"
		moved=no
	fi
	place "$binary-$here"
	begin || true
}
# shellcheck disable=SC2317,SC2329  # the trap below calls it
mend() {
	code=$?
	trap - EXIT
	if [ "$state" = down ]; then
		say "ended early; starting $here again"
		restore || true
		if answers "$here"; then echo "result: kept $here"; else echo "result: down"; fi
	fi
	exit "$code"
}
trap mend EXIT
trap 'exit 1' HUP INT TERM

state=down
unit stop
say "stopped at $(date -u +%H:%M:%S)"
copy=$backups/before-$verb-to-$want-$stamp.tar.gz
set -- -C "$(dirname "$data")" "$(basename "$data")" -C /
for file in $(echo "$also" | tr ',' ' '); do set -- "$@" "${file#/}"; done
tar --sparse -czf "$copy.part" "$@"
gzip -t "$copy.part"
mv "$copy.part" "$copy"
say "copy $copy, $(wc -c <"$copy" | tr -d ' ') bytes, read whole"
if [ "$with_copy" = yes ]; then
	mv "$data" "$aside"
	moved=yes
	unpack "$earlier"
	say "the directory is the copy's; what $here wrote is at $aside"
fi
place "$new"
begin || true
if answers "$want"; then
	state=up
	echo "$here to $want, copy $copy" >>"$last"
	echo "result: done $want"
	exit 0
fi

say "putting $here back on the directory as it is"
restore
state=up
if answers "$here"; then echo "result: kept $here"; exit 1; fi
if [ "$verb" = back ]; then echo "result: down"; exit 1; fi

# The new server wrote something that the old one cannot read: the old one starts on the copy.
say "starting $here on the copy"
unit stop || true
mv "$data" "$data.written-by-$want-$stamp"
unpack "$copy" || say "the copy did not come back whole"
begin || true
if answers "$here"; then echo "result: kept $here"; else echo "result: down"; fi
exit 1
