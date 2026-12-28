#!/usr/bin/env python3
"""Is a message that Brigade accepted ever lost? One real Claude Code session, seven parts (docs/experiments/E23-accepted-messages.md).

usage: python3 -I sitting.py --brigade <released brigade> --server <released brigade-server> --plugin <that release's plugin folder>
                                --out <new folder> [--parts many,network,server,receiver,escaped,killed,settings]

One live Claude Code session in tmux (nothing on the screen), on the account of whoever runs it, and four made-up members who
send to it, driven through the real hooks. The team is on a server of its own on this machine. The live session reaches it
through a relay, which is what "the network" is here: it can be cut while the senders still reach the server.

  many      60 messages while the session is in one turn (Claude Code keeps 50 waiting and drops the rest)
  network   the relay is cut, 3 messages are accepted, the relay is back
  server    the relay is cut, 3 messages are accepted, the server is killed (-9) and started on the same data, the relay is back
  receiver  the session is killed (-9), 3 messages are sent, the same session is resumed
  escaped   5 messages wait in Claude Code's queue during one turn, and Escape ends the turn
  killed    the same, but the session is killed (-9), and the same session is resumed and prompted once more
  settings  a new session each time, with Claude Code's crossSessionInbound at hold and at refuse, on the command line (Brigade
            cannot see it) and in the project's file (it can): what the sender reads, whether the message was read, and whether it
            comes when the same session is resumed without the setting

Each message carries a marker of its own. It was READ when its marker stands in the session's transcript in a line that goes to
the model; a line that only says that Claude Code queued it is counted apart. No answer of the model decides anything.
It needs tmux and git, and opens no window. It deletes nothing, and prints what is left: the folder, and the transcripts' folder in
the Claude configuration directory.
"""
import argparse, json, os, re, secrets, shutil, signal, socket, subprocess, sys, threading, time
from pathlib import Path

ap = argparse.ArgumentParser()
for one in ("brigade", "server", "plugin", "out"): ap.add_argument(f"--{one}", required=True, type=Path)
ap.add_argument("--parts", default="many,network,server,receiver,escaped,killed,settings")
a = ap.parse_args()
OUT = a.out.absolute()
OUT.mkdir(parents=True, exist_ok=False)
RIG, SOCK = f"e23-{secrets.token_hex(3)}", f"e23-{secrets.token_hex(3)}"
ROOT = OUT / RIG
STRIP = re.compile(r"^(CLAUDE|AI_AGENT|BRIGADE_|MUSE_|CODEX_|GROK_|ANTIGRAVITY_|XDG_)")
CLAUDE = Path(os.environ.get("CLAUDE_CONFIG_DIR", Path.home() / ".claude"))
base = {k: v for k, v in os.environ.items() if not STRIP.match(k)}
# What a long turn runs. Each has a name of its own: that of a session that was killed runs on.
WAITS = {part: f"wait-{part}-{RIG}.sh" for part in ("many", "escaped", "killed")}
# The plugin's `brigade` is put at the end of the session's PATH, so no other may stand before it.
base["PATH"] = ":".join(p for p in base["PATH"].split(":") if not re.search(r"/plugins/cache/|/plugin/bin$", p) and not (Path(p) / "brigade").exists())

def say(*words):
    line = time.strftime("%H:%M:%S ") + " ".join(map(str, words)); print(line, flush=True)
    with open(OUT / "summary.txt", "a") as f: f.write(line + "\n")

def stop(why): say("STOPPED:", why); raise SystemExit(64)
def free():
    with socket.socket() as s: s.bind(("127.0.0.1", 0)); return s.getsockname()[1]
def until(what, seconds, every=1.0):
    end = time.time() + seconds
    while time.time() < end:
        if (got := what()): return got
        time.sleep(every)

class Relay:
    """Bytes both ways between a port and the server's, until it is cut: then every connection ends and none is taken."""
    def __init__(self, port, to): self.port, self.to, self.open, self.listens = port, to, set(), None
    def up(self):
        self.listens = socket.create_server(("127.0.0.1", self.port)); threading.Thread(target=self._takes, args=(self.listens,), daemon=True).start()
    def cut(self):
        self.listens.shutdown(socket.SHUT_RDWR) if sys.platform == "linux" else None
        self.listens.close()
        for one in list(self.open):
            try: one.shutdown(socket.SHUT_RDWR)
            except OSError: pass
            one.close()
        self.open.clear()
    def _takes(self, listens):
        while True:
            try: near, _ = listens.accept()
            except OSError: return
            try: far = socket.create_connection(("127.0.0.1", self.to), 5); far.settimeout(None)
            except OSError: near.close(); continue
            self.open |= {near, far}
            for x, y in ((near, far), (far, near)): threading.Thread(target=self._moves, args=(x, y), daemon=True).start()
    def _moves(self, x, y):
        try:
            while (some := x.recv(65536)): y.sendall(some)
        except OSError: pass
        for one in (x, y):
            try: one.shutdown(socket.SHUT_RDWR)
            except OSError: pass
            one.close(); self.open.discard(one)

port, near, control, itself = free(), free(), free(), free()
server = None
def serve():
    global server
    with open(OUT / "server.log", "a") as log:
        server = subprocess.Popen([a.server.absolute(), "--data", ROOT / "server", "--listen", f"127.0.0.1:{port}", "--feed-control", f"127.0.0.1:{control}",
            "--feed-self", f"127.0.0.1:{itself}", "--driver-dir", ROOT / "driver"], stdout=log, stderr=log, env=base)
    def answers():
        try: socket.create_connection(("127.0.0.1", port), 1).close(); return True
        except OSError: return False
    until(answers, 60, 0.2) or stop("the server does not listen: server.log")

class Person:
    def __init__(self, who):
        self.who, self.home, self.sleeper = who, ROOT / who, None
        for one in ("checkout", "config/brigade", "state", "data", "claude", "plugin/bin"): (self.home / one).mkdir(parents=True)
        (self.home / "plugin/bin/brigade").symlink_to(a.brigade.absolute())
        (self.home / "config/brigade/dev-binary").write_text(f"{a.brigade.absolute()}\n")
        subprocess.run(["git", "init", "-q", self.home / "checkout"], check=True)
        self.dirs = {"XDG_CONFIG_HOME": str(self.home / "config"), "XDG_STATE_HOME": str(self.home / "state"), "XDG_DATA_HOME": str(self.home / "data")}
    def run(self, *words, stdin="", session=True):
        env = base | self.dirs | {"CLAUDE_CONFIG_DIR": str(self.home / "claude")}
        if session:
            if not self.sleeper: self.sleeper = subprocess.Popen(["sleep", "7200"])
            env |= {"CLAUDE_PID": str(self.sleeper.pid), "CLAUDE_CODE_SESSION_ID": f"e23-{self.who}", "CLAUDECODE": "1", "CLAUDE_CODE_ENTRYPOINT": "cli",
                    "CLAUDE_PLUGIN_ROOT": str(self.home / "plugin")}
        return subprocess.run([a.brigade.absolute(), *map(str, words)], cwd=self.home / "checkout", env=env, input=stdin, capture_output=True, text=True, timeout=60)
    def start(self):
        return self.run("hook", "session-start", stdin=json.dumps({"session_id": f"e23-{self.who}", "cwd": str(self.home / "checkout"), "hook_event_name": "SessionStart",
                                                                "transcript_path": "/never/read.jsonl", "source": "startup"}))

def team_file(person, at): (person.home / "checkout/.brigade.json").write_text(json.dumps(team | {"url": f"http://127.0.0.1:{at}"}, indent=2) + "\n")
def tmux(*words): return subprocess.run(["tmux", "-L", SOCK, *map(str, words)], capture_output=True, text=True, env=base).stdout
def screen(name=None):
    text = "\n".join(line for line in tmux("capture-pane", "-p", "-t", "live", "-S", "-300").splitlines() if "@" not in line)  # An address can stand in it.
    if name: (OUT / f"screen-{name}.txt").write_text(text)
    return text
def types(text): tmux("send-keys", "-t", "live", "-l", text); time.sleep(1); tmux("send-keys", "-t", "live", "Enter")
def its_map(but=()):
    for f in (live.home / "state/brigade/sessions/by-pid").glob("*.json"):
        if f.name.endswith(".start.json"): continue
        m = json.loads(f.read_text())
        if m.get("brigade_session_id") and m.get("socket_path") and m.get("claude_pid") not in but: return m
def goes(*more, inbound=None):
    env = base | live.dirs | {"DISABLE_AUTOUPDATER": "1"} | ({"CLAUDE_CONFIG_DIR": str(CLAUDE)} if "CLAUDE_CONFIG_DIR" in os.environ else {})
    tmux("new-session", "-d", "-s", "live", "-x", "200", "-y", "50", "-c", live.home / "checkout", "env", "-i", *(f"{k}={v}" for k, v in env.items()),
         "claude", "--no-chrome", "--plugin-dir", a.plugin.absolute(), "--settings", json.dumps({"enabledPlugins": {"brigade@brigade": False}} | ({"crossSessionInbound": inbound} if inbound else {})),
         "--permission-mode", "default", "--allowedTools", ",".join(["Bash(brigade:*)", *(f"Bash(sh {one})" for one in WAITS.values())]), *more)
def trusts(but=()):
    """The question about the folder, if it is asked: Enter only when the mark stands at the yes."""
    def asked(): return "trust" in screen().lower() or its_map(but)
    until(asked, 60)
    if "trust" in screen().lower():
        for _ in range(4):
            if any("❯" in line and "yes" in line.lower() for line in screen().splitlines()): break
            tmux("send-keys", "-t", "live", "Down"); time.sleep(1)
        tmux("send-keys", "-t", "live", "Enter")

def transcripts(): return [f for d in (CLAUDE / "projects").glob(f"*{RIG}*") for f in d.glob("*.jsonl")]
def seen(marks):
    """For each marker the kinds of the transcript's lines it stands in."""
    kinds = {m: set() for m in marks}
    for f in transcripts():
        for line in f.read_text(errors="replace").splitlines():
            hit = [m for m in marks if m in line]
            if hit:
                try: d = json.loads(line)
                except ValueError: continue
                for m in hit: kinds[m].add(f"{d.get('type')}{'/' + d['operation'] if 'operation' in d else ''}")
    return kinds
def twice(marks):
    """The markers that went to the model more than once: a message that is read once stands in one line of these kinds."""
    times = dict.fromkeys(marks, 0)
    for f in transcripts():
        for line in f.read_text(errors="replace").splitlines():
            if any(m in line for m in marks) and json.loads(line).get("type") in ("user", "attachment"):
                for m in marks: times[m] += f"Its mark is {m}." in line
    return {m: n for m, n in times.items() if n > 1}
def read(marks): return [m for m, kinds in seen(marks).items() if any(k in ("user", "attachment") for k in kinds)]

def sends(part, how_many):
    """How many each of the four sends, at once, and the markers of those the server took."""
    taken, refused = [], []
    def one(who, n):
        for k in range(n):
            mark = f"{part.upper()}-{who.who[-1]}{k:02d}-{secrets.token_hex(3)}"
            got = who.run("send", target, "--summary", f"note {k}", "--json", stdin=f"A note that needs no work and no answer. Its mark is {mark}.")
            (taken if got.returncode == 0 else refused).append(mark if got.returncode == 0 else (got.stdout + got.stderr)[:200])
    share = [how_many // 4 + (n < how_many % 4) for n in range(4)]
    all_ = [threading.Thread(target=one, args=pair) for pair in zip(senders, share)]
    began = time.time(); [t.start() for t in all_]; [t.join() for t in all_]
    say(f"{part}: {len(taken)} accepted in {time.time() - began:.1f} s, {len(refused)} refused", *(sorted(set(refused))[:2]))
    return taken
def is_long(part): return bool(subprocess.run(["pgrep", "-f", f"sh {WAITS[part]}"], capture_output=True).stdout)
def long_turn(part):
    types(f"Run exactly this command with the Bash tool, in the foreground, with a timeout of 150000 ms, and then say done: sh {WAITS[part]}")
    if not until(lambda: is_long(part), 60): screen(part + "-start"); stop("the long turn did not begin")
def settings():
    """Each value from each place: what the sender reads, and where the message is afterwards."""
    global target
    gone, file = set(), live.home / "checkout/.claude/settings.local.json"
    def pids():
        for f in (live.home / "state/brigade/sessions/by-pid").glob("*.json"):
            if f.stem.isdigit(): gone.add(int(f.stem))
    for place in ("the command line", "the project's file"):
        for value in ("hold", "refuse"):
            name = f"{value}-{'line' if place == 'the command line' else 'file'}"; pids(); tmux("kill-server"); time.sleep(3)
            if name.endswith("file"): file.parent.mkdir(exist_ok=True); file.write_text(json.dumps({"crossSessionInbound": value}) + "\n")
            goes("-n", f"{RIG}-{name}", inbound=value if name.endswith("line") else None); trusts(gone)
            now = until(lambda: its_map(gone), 120, 2)
            if not now: screen(name); say(f"settings {value} from {place}: the session did not register"); continue
            target = now["brigade_session_id"]; time.sleep(10); types("Say hello in one line."); time.sleep(25); screen(name + "-before")
            mark = f"{name.upper()}-{secrets.token_hex(3)}"
            sent = senders[0].run("send", target, "--summary", "a note", stdin=f"A note that needs no work and no answer. Its mark is {mark}.")
            say(f"settings {value} from {place}: the sender reads (exit {sent.returncode}):", " / ".join((sent.stdout + sent.stderr).split("\n"))[:500])
            time.sleep(60); there = bool(read([mark])); screen(name)
            told = senders[0].run("hook", "prompt", stdin=json.dumps({"session_id": "e23-sender0", "cwd": str(senders[0].home / "checkout"), "hook_event_name": "UserPromptSubmit",
                                                                     "transcript_path": "/never/read.jsonl", "prompt": "go on"}))
            pids(); tmux("kill-server"); time.sleep(3)
            if name.endswith("file"): file.write_text("{}\n")
            goes("--resume", now["claude_session_id"]); trusts(gone); back = until(lambda: its_map(gone), 120, 2); time.sleep(60); screen(name + "-after")
            say(f"RESULT settings {value} from {place}: read within a minute: {there}; read after a resume without the setting "
                f"(same session: {bool(back) and back['brigade_session_id'] == target}): {bool(read([mark]))}; the sender's next prompt says:", (told.stdout + told.stderr)[:300].strip() or "nothing")
def result(part, marks, wait):
    until(lambda: len(read(marks)) == len(marks), wait, 3)
    time.sleep(10)
    got, kinds = read(marks), seen(marks); screen(part)
    (OUT / f"marks-{part}.json").write_text(json.dumps({m: sorted(k) for m, k in kinds.items()}, indent=1))
    lost = [m for m in marks if m not in got]
    say(f"RESULT {part}: accepted {len(marks)}, read {len(got)}, not read {len(lost)}, more than once {twice(marks) or 0}", *(f"{m}: {sorted(kinds[m]) or 'nowhere'};" for m in lost[:12]))
    return lost

live, relay, team, target = None, None, {}, ""
senders = []
try:
    for tool in ("tmux", "git", "claude"): shutil.which(tool) or stop(f"{tool} is needed")
    if shutil.which("brigade", path=base["PATH"]): stop("another brigade is on the PATH")
    ROOT.mkdir(); (ROOT / "driver").mkdir(); serve(); relay = Relay(near, port); relay.up()
    say(subprocess.run(["claude", "--version"], capture_output=True, text=True, env=base).stdout.strip(), "| brigade",
        subprocess.run([a.brigade.absolute(), "version"], capture_output=True, text=True, env=base).stdout.split("\n")[0], "|", a.server.name)
    live = Person("live"); secret = ROOT / "join.secret"
    made = live.run("team", "create", "--adapter", "rest", "--url", f"http://127.0.0.1:{near}", "--name", RIG, "--label", "live@e23.invalid", "--secret-file", secret, session=False)
    if made.returncode: stop(f"team create: {made.stderr[:300]}")
    team = json.loads((live.home / "checkout/.brigade.json").read_text())
    for one in WAITS.values(): (live.home / "checkout" / one).write_text("sleep 90\n")
    for n in range(4):
        one = Person(f"sender{n}"); senders.append(one); team_file(one, port); one.start()
        joined = one.run("team", "join", "--secret-file", secret, "--label", f"sender{n}@e23.invalid")
        if joined.returncode: stop(f"{one.who} did not join: {joined.stderr[:300]}")
        one.start()
    goes("-n", RIG); trusts()
    now = until(its_map, 120, 2) or stop("the live session did not register: " + str(screen("start") and OUT / "screen-start.txt"))
    target = now["brigade_session_id"]; say("the live session is registered")
    time.sleep(10); types("Say hello in one line."); time.sleep(25)
    lost = {}
    for part in a.parts.split(","):
        if part == "many":
            long_turn(part)
            marks = sends("many", 60)
            say("many: the turn was still running after the last was accepted:", is_long(part))
            lost[part] = result(part, marks, 200)
        elif part == "network":
            relay.cut(); time.sleep(3); marks = sends("network", 3); time.sleep(45)
            say("network: read while it was cut:", len(read(marks))); relay.up(); lost[part] = result(part, marks, 240)
        elif part == "server":
            relay.cut(); time.sleep(3); marks = sends("server", 3); server.kill(); server.wait(); say("server: killed"); time.sleep(5)
            serve(); relay.up(); lost[part] = result(part, marks, 240)
        elif part == "receiver":
            pid = its_map()["claude_pid"]; native = its_map()["claude_session_id"]; os.kill(pid, signal.SIGKILL); say("receiver: killed"); time.sleep(2)
            marks = sends("receiver", 3); time.sleep(10); tmux("kill-server"); time.sleep(1)
            goes("--resume", native); trusts((pid,)); back = until(lambda: its_map((pid,)), 120, 2)
            say("receiver: it is back as the same session of the team:", bool(back) and back["brigade_session_id"] == target)
            time.sleep(10); lost[part] = result(part, marks, 240)
        elif part in ("escaped", "killed"):
            long_turn(part); marks = sends(part, 5); time.sleep(8); screen(part + "-before")
            say(f"{part}: in Claude Code's queue and not read, before:", sum(kinds == {"queue-operation/enqueue"} for kinds in seen(marks).values()))
            if part == "escaped": tmux("send-keys", "-t", "live", "Escape")
            else:
                pid, native = its_map()["claude_pid"], its_map()["claude_session_id"]; os.kill(pid, signal.SIGKILL); time.sleep(12)
                tmux("kill-server"); time.sleep(1); goes("--resume", native); trusts((pid,)); back = until(lambda: its_map((pid,)), 120, 2)
                say("killed: it is back as the same session of the team:", bool(back) and back["brigade_session_id"] == target)
            lost[part] = result(part, marks, 60)
            if lost[part]:
                types("Say hello in one line."); time.sleep(30); screen(part + "-prompt"); lost[part] = [m for m in marks if m not in read(marks)]
                say(f"{part}: not read after one more prompt:", len(lost[part]))
        elif part == "settings": settings()
        else: stop(f"no part {part}")
    say("not read, by part:", {part: len(those) for part, those in lost.items()})
finally:
    tmux("kill-server"); time.sleep(3)
    for f in (ROOT / "live/state/brigade/watchers").glob("*.json"):
        try: os.kill(json.loads(f.read_text())["pid"], signal.SIGTERM)
        except (OSError, KeyError, ValueError): pass
    for one in senders:
        if one.sleeper: one.sleeper.kill()
    if live and live.sleeper: live.sleeper.kill()
    if server: server.terminate()
    say("left:", ROOT, *{str(f.parent) for f in transcripts()})
