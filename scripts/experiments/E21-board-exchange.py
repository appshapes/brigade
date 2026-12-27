#!/usr/bin/env python3
"""How long a change to the Brigade Board takes from one machine to another through the team's Brigade server.

usage, from the repository root after `make build`:

  scripts/experiments/E21-board-exchange.py --server <a brigade-server binary> [--delay-ms 58] [--board <folder>]
  scripts/experiments/E21-board-exchange.py --url <https://…> [--certificate sha256:<…>] [--create-token-file <file>]

The first form starts the server itself, on a directory of its own, and holds every byte back in a small proxy to
give a round trip of --delay-ms, a new connection one round trip more. The second measures a server that runs. It
creates a team named `board-measure` there, whose two members leave at the end; what is left of it is its record on
the server, which the server's operator removes with `brigade-server --data <dir> --remove-team <team_ref>` while the
server is stopped. So it is for a server whose operator
says so, after an update to a release that keeps boards (work item 584).

Two members, each with a configuration and a state directory of their own, run what a session runs: the real hooks
with a sleeping process as the session, the detached watchers, and `brigade work-item comment` as a process for each
change. Neither has a sync engine. A thread looks into both folders every millisecond and takes the time at which
the change's file is there. --board loads a copy of a board's folder first, and measures the first push of it and
the first reading into an empty folder.

Printed are the median and the 90th percentile in ms; the exit status is 0 when 90 of 100 changes are in the other
folder in under half a second after they are in the first. Everything is under one temporary directory, removed at
the end. Python 3.9 and its standard library alone.
"""

import argparse
import asyncio
import json
import os
import shutil
import signal
import socket
import statistics
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
BRIGADE = REPO / "bin" / "brigade"
LIMIT_MS = 500
WAIT_S = 120


def until(what, cond, every=0.02):
    end = time.monotonic() + WAIT_S
    while True:
        got = cond()
        if got:
            return got
        if time.monotonic() > end:
            sys.exit(f"E21: {what} did not happen in {WAIT_S} s")
        time.sleep(every)


class Proxy(threading.Thread):
    """Hands every byte on after half the round trip."""

    def __init__(self, port, delay_ms):
        super().__init__(daemon=True)
        self.to, self.half, self.port = port, delay_ms / 2000, None
        self.up = threading.Event()

    def run(self):
        asyncio.run(self.serve())

    async def serve(self):
        server = await asyncio.start_server(self.connection, "127.0.0.1", 0)
        self.port = server.sockets[0].getsockname()[1]
        self.up.set()
        await server.serve_forever()

    async def connection(self, reader, writer):
        far_reader, far_writer = await asyncio.open_connection("127.0.0.1", self.to)
        opened = asyncio.get_running_loop().time()
        await asyncio.gather(
            # What the client sends first waits for the round trip that opens a real connection.
            self.carry(reader, far_writer, opened + 2 * self.half),
            self.carry(far_reader, writer, 0),
        )

    async def carry(self, reader, writer, not_before):
        loop, queue = asyncio.get_running_loop(), asyncio.Queue()

        async def write():
            while True:
                at, data = await queue.get()
                await asyncio.sleep(max(0, at - loop.time()))
                if not data:
                    break
                writer.write(data)
                await writer.drain()

        writing = asyncio.ensure_future(write())
        try:
            while True:
                data = await reader.read(1 << 16)
                await queue.put((max(loop.time(), not_before) + self.half, data))
                if not data:
                    break
            await writing
        except OSError:
            writing.cancel()
        finally:
            writer.close()


class Member:
    def __init__(self, root, name, checkout):
        self.name, self.checkout = name, checkout
        self.home = root / name
        for part in ("home", "config", "state", "cache", "data", "claude"):
            (self.home / part).mkdir(parents=True)
        self.sleeper = subprocess.Popen(["/bin/sleep", "86400"])
        self.socket = socket.socket(socket.AF_UNIX)
        self.socket_path = str(root / (name + ".sock"))
        self.socket.bind(self.socket_path)
        self.socket.listen()
        self.plugin = root / "plugin"

    def env(self, session=True):
        env = {
            "PATH": "/usr/bin:/bin",
            "HOME": str(self.home / "home"),
            "XDG_CONFIG_HOME": str(self.home / "config"),
            "XDG_STATE_HOME": str(self.home / "state"),
            "XDG_CACHE_HOME": str(self.home / "cache"),
            "XDG_DATA_HOME": str(self.home / "data"),
            "CLAUDE_CONFIG_DIR": str(self.home / "claude"),
            "CLAUDE_PLUGIN_ROOT": str(self.plugin),
        }
        if session:
            env.update(
                CLAUDE_PID=str(self.sleeper.pid),
                CLAUDE_CODE_SESSION_ID=f"native-{self.name}",
                CLAUDECODE="1",
                CLAUDE_CODE_ENTRYPOINT="cli",
                CLAUDE_CODE_MESSAGING_SOCKET=self.socket_path,
                CLAUDE_CODE_MESSAGING_TOKEN="a-token-of-the-measurement",
            )
        return env

    def run(self, *args, stdin="", session=True, check=True):
        done = subprocess.run(
            [str(BRIGADE), *args], input=stdin, capture_output=True, text=True, cwd=self.checkout, env=self.env(session)
        )
        if check and done.returncode != 0:
            sys.exit(f"E21: {self.name}: brigade {' '.join(args[:2])}: exit {done.returncode}\n{done.stdout}{done.stderr}")
        return done.stdout

    def hook(self, which, event, **more):
        doc = {"session_id": f"native-{self.name}", "cwd": str(self.checkout), "hook_event_name": event, **more}
        return self.run("hook", which, stdin=json.dumps(doc))

    def start(self):
        said = self.hook("session-start", "SessionStart", source="startup")
        if "team's Brigade server" not in said:
            sys.exit(f"E21: {self.name}'s session does not have the board from the server: is it 0.11.0 or later?\n{said}")

    def board(self):
        """The board's folder, from the map the hook wrote."""
        path = self.home / "state" / "brigade" / "sessions" / "by-pid" / f"{self.sleeper.pid}.json"
        return Path(json.loads(path.read_text())["board_folder"])

    def follows(self):
        """Whether the watcher has read the board and follows it."""
        logs = (self.home / "state" / "brigade" / "logs").glob("*.log")
        return any("exchanges the team's board" in log.read_text() for log in logs)

    def end(self):
        self.run("hook", "session-end", stdin=json.dumps(
            {"session_id": f"native-{self.name}", "cwd": str(self.checkout), "hook_event_name": "SessionEnd", "reason": "exit"}
        ), check=False)
        self.sleeper.kill()
        self.sleeper.wait()


def files(folder):
    return sum(1 for _ in folder.glob("*/**/*.json")) if folder.is_dir() else 0


def line(what, times):
    ordered = sorted(times)
    p90 = ordered[max(0, -(-len(ordered) * 9 // 10) - 1)]
    print(f"{what:<58} {statistics.median(ordered):7.0f} / {p90:.0f}")
    return p90


def start_server(binary, root, delay_ms):
    """A server of our own behind the proxy: its url, its certificate's fingerprint and its process."""
    data, address, log = root / "data", root / "address", root / "server.log"
    with open(log, "w") as out:
        server = subprocess.Popen(
            [binary, "--data", str(data), "--listen", "127.0.0.1:0", "--tls-self-signed", "--address-file", str(address)],
            stdout=out, stderr=out,
        )
    until("the server's start", lambda: address.exists() and "(certificate " in log.read_text())
    port = int(address.read_text().strip().rsplit(":", 1)[1])
    pin = log.read_text().split("(certificate ", 1)[1].split(")", 1)[0]
    if delay_ms:
        proxy = Proxy(port, delay_ms)
        proxy.start()
        proxy.up.wait()
        port = proxy.port
    return f"https://127.0.0.1:{port}", pin, server


def look(folder, known, seen, key):
    """Takes the time at which the folder has a change file it did not have."""
    while True:
        if any(name.endswith(".json") and name[0] != "." and name not in known for name in os.listdir(folder)):
            seen[key] = time.monotonic()
            return
        time.sleep(0.001)


def measure(alice, bob, changes):
    item = json.loads(alice.run("work-item", "add", "--json", stdin="Measured\n"))["result"]["item"]
    here, there = (m.board() / "items" / item["id"] for m in (alice, bob))
    until("the first work item in the other folder", there.is_dir)
    rows = {"the command itself": [], "from its start to the other folder": [], "from the one folder to the other": []}
    for n in range(changes):
        until("the change before in both folders", lambda: set(os.listdir(here)) == set(os.listdir(there)))
        known, seen = set(os.listdir(here)), {}
        looking = [threading.Thread(target=look, args=(d, known, seen, d), daemon=True) for d in (here, there)]
        for thread in looking:
            thread.start()
        begun = time.monotonic()
        alice.run("work-item", "comment", str(item["number"]), stdin=f"Change {n}\n")
        ended = time.monotonic()
        until(f"change {n} in the other folder", lambda: len(seen) == 2)
        for row, took in zip(rows.values(), (ended - begun, seen[there] - begun, seen[there] - seen[here])):
            row.append(took * 1000)
    return rows


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--server")
    ap.add_argument("--delay-ms", type=int, default=58)
    ap.add_argument("--board", type=Path)
    ap.add_argument("--url")
    ap.add_argument("--certificate")
    ap.add_argument("--create-token-file")
    ap.add_argument("--changes", type=int, default=40)
    opt = ap.parse_args()
    if bool(opt.server) == bool(opt.url):
        ap.error("either --server or --url")
    if opt.url and opt.board:
        ap.error("--board is for a server of the measurement's own: a board is never copied to one that runs")
    if not BRIGADE.exists():
        sys.exit("E21: run `make build` first")

    root = Path(tempfile.mkdtemp(prefix="e21-"))
    os.chmod(root, 0o700)
    members, server = [], None
    try:
        checkout = root / "project"
        (checkout / ".git").mkdir(parents=True)
        (root / "plugin" / "bin").mkdir(parents=True)
        (root / "plugin" / "bin" / "brigade").symlink_to(BRIGADE)
        url, pin = opt.url, opt.certificate
        if opt.server:
            url, pin, server = start_server(opt.server, root, opt.delay_ms)
        alice, bob = Member(root, "alice", checkout), Member(root, "bob", checkout)
        members = [alice, bob]
        secret = root / "team.secret"
        create = ["team", "create", "--adapter", "rest", "--url", url, "--name", "board-measure", "--label", "alice", "--secret-file", str(secret)]
        if pin:
            create += ["--certificate", pin]
        if opt.create_token_file:
            create += ["--create-token-file", opt.create_token_file]
        alice.run(*create, session=False)
        team_file = checkout / ".brigade.json"
        team = json.loads(team_file.read_text())
        team["sync"] = {"board": True}
        team_file.write_text(json.dumps(team))

        print(f"{'the median / the 90th percentile, in ms':<58} {'on ' + url if opt.url else f'{opt.delay_ms} ms round trip, simulated'}")
        whole = 0
        if opt.board:
            # The board's folder has the same name on every machine of the team: the first session makes it.
            alice.start()
            until("alice's watcher", alice.follows)
            folder = alice.board()
            alice.hook("session-end", "SessionEnd", reason="exit")
            shutil.copytree(opt.board, folder, dirs_exist_ok=True, ignore=shutil.ignore_patterns(".*"))
            whole = files(folder)
        begun = time.monotonic()
        alice.start()
        until("alice's watcher", alice.follows)
        bob.hook("session-start", "SessionStart", source="startup")
        bob.run("team", "join", "--secret-file", str(secret), "--label", "bob")
        if whole:
            pushed = next((root / "alice" / "state" / "brigade" / "board-exchange").glob("*/server-has"))
            until("the first push", lambda: pushed.read_text().count(".json") >= whole)
            print(f"{f'the whole board, {whole} files, pushed':<58} {(time.monotonic() - begun) * 1000:7.0f}")
        begun = time.monotonic()
        bob.start()
        until("bob's watcher", bob.follows)
        if whole:
            until("the first reading", lambda: files(bob.board()) >= whole)
            print(f"{'the whole board, read into an empty folder':<58} {(time.monotonic() - begun) * 1000:7.0f}")
        for row, times in (rows := measure(alice, bob, opt.changes)).items():
            line(row, times)
        times = rows["from the one folder to the other"]
        within = sum(t < LIMIT_MS for t in times)
        print(f"{within} of {len(times)} changes were in the other folder in under {LIMIT_MS} ms")
        return 0 if within * 10 >= len(times) * 9 else 1
    finally:
        for member in members:
            member.end()
            if opt.url:
                member.run("team", "leave", session=False, check=False)
        if server:
            server.send_signal(signal.SIGTERM)
            server.wait()
        shutil.rmtree(root, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main())
