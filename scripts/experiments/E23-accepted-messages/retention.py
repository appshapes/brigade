#!/usr/bin/env python3
"""How long a Brigade server keeps a message that nobody fetched (docs/experiments/E23-accepted-messages.md): the released server with
its wall clock moved ahead by `clock.c`, which macOS alone puts into a process this way.

usage: python3 -I retention.py <released brigade> <released brigade-server> <new folder>

Made-up members on a server of its own on this machine, through the real hooks, each with an inbox of its own; no model runs.
A session is off while its process is gone. The server is stopped and started on the same data with its clock ahead by 3 days, 6 days, 6 days 20 hours, 7 days 1 hour and 8 days.
"""
import json, os, re, signal, socket, subprocess, sys, tempfile, threading, time
from pathlib import Path
B, SERVER, OUT = (Path(x).absolute() for x in sys.argv[1:4]); OUT.mkdir()
STRIP = re.compile(r"^(CLAUDE|AI_AGENT|BRIGADE_|MUSE_|CODEX_|GROK_|ANTIGRAVITY_|XDG_|DYLD_)")
base = {k: v for k, v in os.environ.items() if not STRIP.match(k)}
subprocess.run(["clang", "-dynamiclib", "-o", OUT / "clock.dylib", Path(__file__).parent / "clock.c"], check=True)
hide = lambda s: re.sub(r"brg1\.[\w.-]+", "<secret>", s).strip()
def log(*x):
    x = " ".join(map(str, x)); print(x, flush=True); open(OUT / "log.txt", "a").write(x + "\n")
with socket.socket() as s: s.bind(("127.0.0.1", 0)); port = s.getsockname()[1]
srv = None
def serve(ahead=0):
    global srv
    if srv: srv.terminate(); srv.wait(60)
    srv = subprocess.Popen([SERVER, "--data", OUT / "server", "--listen", f"127.0.0.1:{port}", "--log", "file"], stdout=open(OUT / "server.log", "a"), stderr=subprocess.STDOUT,
                           env=base | {"DYLD_INSERT_LIBRARIES": str(OUT / "clock.dylib"), "BRIGADE_CLOCK_AHEAD": str(ahead)})
    for _ in range(200):
        try: socket.create_connection(("127.0.0.1", port), 1).close(); return
        except OSError: time.sleep(0.1)
    raise SystemExit("the server does not listen")
class P:
    all = []
    def __init__(s, who):
        s.who, s.h, s.frames, s.sl = who, OUT / who, [], None; P.all.append(s); s.cwd = s.h / "checkout"
        for d in ("checkout", "config", "state", "claude/sessions", "home", "plugin/bin"): (s.h / d).mkdir(parents=True)
        (s.h / "plugin/bin/brigade").symlink_to(B); subprocess.run(["git", "init", "-q", s.cwd], check=True)
        s.sock = tempfile.mkdtemp(prefix="e23-", dir="/tmp") + "/inbox.sock"; l = socket.socket(socket.AF_UNIX); l.bind(s.sock); os.chmod(s.sock, 0o600); l.listen(8)
        def take():
            while True:
                c, _ = l.accept()
                with c, c.makefile() as f:
                    for line in f:
                        if '"message"' in line: s.frames.append(json.loads(line)["message"]["content"])
        threading.Thread(target=take, daemon=True).start()
    def term(s): return base | {"HOME": str(s.h / "home"), "XDG_STATE_HOME": str(s.h / "state"), "CLAUDE_CONFIG_DIR": str(s.h / "claude"), "BRIGADE_CONFIG_DIR": str(s.h / "config")}
    def env(s): return {k: v for k, v in s.term().items() if k != "BRIGADE_CONFIG_DIR"} | {"CLAUDE_PID": str(s.sl.pid), "CLAUDE_CODE_SESSION_ID": f"n-{s.who}", "CLAUDECODE": "1", "CLAUDE_CODE_ENTRYPOINT": "cli", "CLAUDE_PLUGIN_ROOT": str(s.h / "plugin"), "CLAUDE_PLUGIN_OPTION_CONFIG_DIR": str(s.h / "config"), "CLAUDE_CODE_MESSAGING_SOCKET": s.sock, "CLAUDE_CODE_MESSAGING_TOKEN": "token-of-no-session"}
    def run(s, *w, stdin="", term=False):
        r = subprocess.run([B, *map(str, w)], cwd=s.cwd, env=s.term() if term else s.env(), input=stdin, capture_output=True, text=True, timeout=90)
        r.all = hide(r.stdout + r.stderr); open(OUT / "log.txt", "a").write(f"   [{s.who}] {' '.join(map(str, w))} -> {r.returncode}\n      " + r.all.replace("\n", "\n      ") + "\n"); return r
    def hook(s, name, event, **more): return s.run("hook", name, stdin=json.dumps({"session_id": f"n-{s.who}", "cwd": str(s.cwd), "hook_event_name": event, "transcript_path": "/never/read.jsonl", "permission_mode": "default"} | more))
    def on(s, source="startup"):
        if s.sl: s.off()
        s.sl = subprocess.Popen(["sleep", "3600"])
        (s.h / f"claude/sessions/{s.sl.pid}.json").write_text(json.dumps({"pid": s.sl.pid, "sessionId": f"n-{s.who}", "cwd": str(s.cwd), "startedAt": 1788089611588, "procStart": "Sun Aug 30 11:33:27 2026", "version": "2.1.259", "peerProtocol": 1, "kind": "interactive", "entrypoint": "cli", "messagingSocketPath": s.sock, "name": s.who, "nameSource": "user", "nameSince": 1788091073682, "status": "busy", "updatedAt": 1788091073682, "statusUpdatedAt": 1788091063200}))
        return s.hook("session-start", "SessionStart", source=source)
    def off(s): s.hook("session-end", "SessionEnd", reason="other"); s.sl.kill(); s.sl.wait(); s.sl = None
    def id(s): return json.loads((s.h / f"state/brigade/sessions/by-pid/{s.sl.pid}.json").read_text()).get("brigade_session_id")
def listed(): return {x["session_id"]: x.get("state") for x in json.loads(alice.run("sessions", "--json", "--all", term=True).stdout)["result"]["sessions"]}
def send(who, words):
    r = alice.run("send", ids[who], "--json", stdin=f"{words} for {who}."); log(f"  sent to {who}: exit {r.returncode}", r.all[:330] if r.returncode else ""); return r
def back(who, what):
    p = people[who]; r = p.on("resume"); time.sleep(8); same = p.id() == ids[who]
    log(f"  {who} is back as {'the same session' if same else 'ANOTHER session'}; {what}: {'READ' if any(f'for {who}.' in f for f in p.frames) else 'NOT READ'} ({len(p.frames)} frames)")
D, H = 86400, 3600
try:
    serve(); alice = P("alice"); alice.sl = subprocess.Popen(["sleep", "3600"]); secret = OUT / "join"
    r = alice.run("team", "create", "--adapter", "rest", "--url", f"http://127.0.0.1:{port}", "--name", "e23", "--label", "alice@e23.invalid", "--secret-file", secret, term=True); assert r.returncode == 0, r.all
    alice.sl.kill(); alice.sl = None; alice.on(); tf = (alice.cwd / ".brigade.json").read_text(); people, ids = {}, {}
    for who in ("a3", "a6", "a8", "b6", "b7", "b8", "held"):
        p = people[who] = P(who); (p.cwd / ".brigade.json").write_text(tf); p.on(); r = p.run("team", "join", "--secret-file", secret, "--label", f"{who}@e23.invalid"); assert r.returncode == 0, r.all; p.on("resume"); ids[who] = p.id()
    people["held"].run("inbound", "hold"); time.sleep(3)
    for who in ("a3", "a6", "a8", "b6", "b7", "b8"): people[who].off()
    log("day 0: six are off, one holds"); [send(w, "Accepted on day 0") for w in ("a3", "a6", "a8", "held")]; time.sleep(3)
    for ahead, title in ((3 * D, "3 days"), (6 * D, "6 days"), (6 * D + 20 * H, "6 days 20 hours"), (7 * D + H, "7 days 1 hour"), (8 * D, "8 days")):
        alice.off(); people["held"].off(); serve(ahead); ra = alice.on("resume"); people["held"].on("resume"); time.sleep(4)
        now = listed(); log(f"{title}: the team's list still has", [w for w, i in ids.items() if i in now], "| alice:", ra.all[:160])
        if ahead == 3 * D: back("a3", "accepted 3 days before")
        if ahead == 6 * D: [send(w, "Accepted on day 6") for w in ("b6", "b7", "b8")]
        if ahead == 6 * D + 20 * H: back("a6", "accepted 6 days 20 hours before"); back("b6", "accepted 20 hours before, off for 6 days 20 hours")
        if ahead == 7 * D + H: back("b7", "accepted 25 hours before, off for 7 days 1 hour")
        if ahead == 8 * D:
            send("b8", "Accepted on day 8"); back("a8", "accepted 8 days before"); back("b8", "accepted 2 days before, off for 8 days")
            h = people["held"]; time.sleep(75); r = h.run("inbox", term=True); log("  held: its inbox on day 8:", r.all[:300]); r = h.run("inbox", "release", "--session", ids["held"], "--all", term=True); h.run("inbound", "accept"); time.sleep(6)
            log(f"  held: the message it held for 8 days: {'READ' if h.frames else 'NOT READ'}", r.all[:200]); r = alice.hook("prompt", "UserPromptSubmit", prompt="go on"); log("  what alice, the sender, is told:", r.all[:400] or "nothing"); r = alice.run("inbox", term=True); log("  alice's inbox:", r.all[:200])
finally:
    for p in P.all:
        for f in (p.h / "state/brigade/watchers").glob("*.json"):
            try: os.kill(json.loads(f.read_text())["pid"], signal.SIGTERM)
            except Exception: pass
        if p.sl: p.sl.kill()
    if srv: srv.kill()
