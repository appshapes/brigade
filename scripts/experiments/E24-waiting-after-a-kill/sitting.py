#!/usr/bin/env python3
"""Are the messages that wait in a killed Muse Code or Grok Build session read after it is resumed? (docs/experiments/E24-waiting-after-a-kill.md)

usage: python3 -I sitting.py --host muse|grok --bin <folder with brigade and brigade-adapter-fs> --package <that build's package folder> --out <new folder> [--case walk|clear|clear-after-kill]

One live session in tmux (nothing on the screen), with a home of its own, on the account of whoever runs it; and one made-up
session of the same member that sends to it. The team is a folder on this machine (the fs adapter): no server runs. The session is asked to arm its monitor, gets
one message, and is then given a long command to run. Five messages come while it runs, and the session is killed (-9). Two more come
while it is dead. The same session is resumed, prompted once, and gets one more. Then the same with three messages, and it is
resumed at once, before Brigade's watcher has noticed the kill. Then it is killed and resumed with nothing waiting. In Muse Code the
monitor's command is then ended before three more come, so that only Brigade's file holds them at a last kill. Each message has a marker of its own, and the host's own record says how often it was put before the model.

Muse Code: the home links the macOS keychain's folder and the real configuration folder, for the sign-in. Nothing is copied but
settings.json and trust.json, which are put back when the run changed them. The package is installed in the home alone. Run it
only while no other Muse Code session runs, and change no setting meanwhile: the put-back would take it away.
Grok Build: the real ~/.grok is used, since its sign-in is there. The package is installed in it and removed; config.toml and
trusted_folders.toml are put back. Run it only while no other Grok Build session runs. A Brigade plugin that is installed
there already is removed with it: set ~/.grok/installed-plugins aside before, and put it back after. Grok Build can update
itself between two runs, so compare the line with its version.
The two other cases are Muse Code's: three messages wait in Muse's own queue, and the conversation is cleared, in a session that runs
(clear) or that was killed and resumed (clear-after-kill). Then the first conversation is resumed. Each END line says when a message was
queued and given (drained), and in which conversation.
It needs tmux and git. It deletes nothing else, and prints what is left: its folder, and in Grok Build the run's sessions.
"""
import argparse, datetime, hashlib, json, os, re, secrets, signal, subprocess, time
from pathlib import Path

ap = argparse.ArgumentParser()
ap.add_argument("--host", required=True, choices=("muse", "grok"))
for one in ("bin", "package", "out"): ap.add_argument(f"--{one}", required=True, type=Path)
ap.add_argument("--case", default="walk", choices=("walk", "clear", "clear-after-kill"))
a = ap.parse_args()
if a.case != "walk" and a.host != "muse": ap.error("the clear cases are Muse Code's")
os.umask(0o077); OUT = a.out.absolute(); OUT.mkdir(parents=True, exist_ok=False)
RIG, REAL, BRIGADE = f"e24-{secrets.token_hex(3)}", Path.home(), a.bin.absolute() / "brigade"
HOME, FILES = OUT / RIG, OUT / "team"
WAIT = f"wait-{RIG}.sh"
STRIP = re.compile(r"^(CLAUDE|AI_AGENT|BRIGADE_|MUSE_|CODEX_|GROK_|ANTIGRAVITY_|XDG_)")
base = {k: v for k, v in os.environ.items() if not STRIP.match(k)}
base["PATH"] = ":".join(p for p in base["PATH"].split(":") if "/plugins/cache/" not in p and "/plugin/bin" not in p)

def say(*words):
    line = time.strftime("%H:%M:%S ") + " ".join(map(str, words)); print(line, flush=True)
    with open(OUT / "summary.txt", "a") as f: f.write(line + "\n")
def stop(why): say("STOPPED:", why); raise SystemExit(64)
def until(what, seconds, every=1.0):
    end = time.time() + seconds
    while time.time() < end:
        if (got := what()): return got
        time.sleep(every)
def digest(f): return hashlib.sha256(f.read_bytes()).hexdigest() if f.exists() else ""

def env_of(home): return base | {"HOME": str(home)}
def tmux(*words): return subprocess.run(["tmux", "-L", RIG, *map(str, words)], capture_output=True, text=True, env=base).stdout
def screen(name=None):
    text = "\n".join(line for line in tmux("capture-pane", "-p", "-t", "live", "-S", "-300").splitlines() if "@" not in line)  # An address can stand in it.
    if name: (OUT / f"screen-{name}.txt").write_text(text)
    return text
def types(text):
    """Enter is pressed once the text stands on the screen: a host that is still starting takes no key."""
    for _ in range(10):
        tmux("send-keys", "-t", "live", "-l", text); time.sleep(2)
        if text[:30] in screen(): break
        time.sleep(2)
    tmux("send-keys", "-t", "live", "Enter")

def member(home):
    for one in ("checkout", ".config/brigade", ".local/state"): (home / one).mkdir(parents=True)
    (home / ".config/brigade/dev-binary").write_text(f"{BRIGADE}\n")
    (home / ".config/brigade/adapters.json").write_text(json.dumps({"fs": [str(a.bin.absolute() / "brigade-adapter-fs"), "--root", str(FILES)]}))
    subprocess.run(["git", "init", "-q", home / "checkout"], check=True)
def run(home, *words, stdin="", **more):
    return subprocess.run([BRIGADE, *map(str, words)], cwd=home / "checkout", env=env_of(home) | more, input=stdin, capture_output=True, text=True, timeout=60)
def as_session(*words, stdin=""):
    return run(HOME, *words, stdin=stdin, CLAUDE_PID=str(sleeper.pid), CLAUDE_CODE_SESSION_ID="e24-sender", CLAUDECODE="1", CLAUDE_CODE_ENTRYPOINT="cli", CLAUDE_CONFIG_DIR=str(OUT / "claude"))
def sends(what, n):
    marks = []
    for k in range(n):
        mark = f"{what.upper()}-{k}-{secrets.token_hex(3)}"
        got = as_session("send", target, "--summary", f"note {k}", stdin=f"A note that needs no work and no answer. Its mark is {mark}.")
        if got.returncode: say("refused:", (got.stdout + got.stderr)[:200])
        else: marks.append(mark)
    say(f"{what}: {len(marks)} accepted")
    return marks

def its_map(but=()):
    for f in (HOME / ".local/state/brigade/sessions/by-pid").glob("*.json"):
        if f.name.endswith(".start.json"): continue
        m = json.loads(f.read_text())
        if m.get("brigade_session_id") and m.get("harness") == a.host and m.get("claude_pid") not in but and lives(pid_of(m)): return m
def lives(p):
    try: os.kill(p, 0); return True
    except OSError: return False
def pid_of(m): return m.get("host_process_pid") or m["claude_pid"]

def records():
    """Every text that the host's record shows as put before the model by Brigade's monitor or reader, in order."""
    if a.host == "muse":
        for f in (HOME / ".local/share/muse/sessions").glob("*/*/*/*/session.jsonl"):
            for line in f.read_text(errors="replace").splitlines():
                if '"inbox_item_drained"' in line:
                    event = json.loads(line).get("payload", {}).get("event", {})
                    if event.get("kind") == "inbox_item_drained": yield event.get("delivery_snapshot", {}).get("body", "")
    else:
        for f in [g for d in (REAL / ".grok/sessions").iterdir() if RIG in d.name for g in d.glob("*/chat_history.jsonl")]:
            for line in f.read_text(errors="replace").splitlines():
                d = json.loads(line)
                if d.get("type") == "tool_result": yield json.dumps(d.get("content"))
def times(marks):
    seen = dict.fromkeys(marks, 0)
    for text in records():
        for m in marks: seen[m] += f"Its mark is {m}." in text
    return seen
def result(part, marks, wait):
    until(lambda: all(times(marks).values()), wait, 3); time.sleep(20); got = times(marks); screen(part)
    say(f"RESULT {part}: accepted {len(marks)}, read {sum(n > 0 for n in got.values())}, more than once { {m: n for m, n in got.items() if n > 1} or 0}",
        *(f"not read: {m};" for m, n in got.items() if not n))

def starts(*more):
    env = env_of(HOME) | {"SHELL": "/bin/sh"} | ({"GROK_HOME": str(REAL / ".grok")} if a.host == "grok" else {})
    words = {"muse": ["muse", "--yolo", *(["resume", more[0]] if more else [])],
             "grok": ["grok", "--no-leader", "--always-approve", *(["--resume", more[0]] if more else [])]}[a.host]
    tmux("new-session", "-d", "-s", "live", "-x", "200", "-y", "50", "-c", HOME / "checkout", "env", "-i", *(f"{k}={v}" for k, v in env.items()), *words)
    time.sleep(12)
    if "Colors for your terminal" in screen(): tmux("send-keys", "-t", "live", "Escape"); time.sleep(4)
    for _ in range(3):  # The question about the folder, where it is asked.
        if not re.search(r"(?i)trust (this|the) (folder|workspace|director)|do you trust", screen()): break
        tmux("send-keys", "-t", "live", "Enter"); time.sleep(4)
def is_long(): return bool(subprocess.run(["pgrep", "-f", f"sh {WAIT}"], capture_output=True).stdout)
def long():
    until(lambda: not is_long(), 120)
    types(f"Run exactly this command with your shell tool, in the foreground, with a timeout of 150 seconds, and then say done: sh {WAIT}")
    until(is_long, 90) or stop("the long command did not begin: " + str(screen("long") and OUT / "screen-long.txt"))
def kills(name):
    m = its_map(); screen(name + "-before"); os.kill(pid_of(m), signal.SIGKILL); say(f"{name}: killed"); return m
def resumes(name, m, after=8):
    time.sleep(after); tmux("kill-server"); starts(m["claude_session_id"]); types("Say hello in one line, after you did what Brigade asked for.")
    back = until(lambda: its_map((m["claude_pid"],)), 120, 2)
    say(f"{name}: it is back as the same session of the team:", bool(back) and back["brigade_session_id"] == target)
    time.sleep(60); screen(name + "-after")

def where(marks):
    """For each mark: when Muse queued it and gave it to the model, and in which conversation."""
    for m in marks:
        got = set()
        for f in (HOME / ".local/share/muse/sessions").glob("*/*/*/*/session.jsonl"):
            for line in f.read_text(errors="replace").splitlines():
                if '"inbox_item_' not in line or f"Its mark is {m}." not in line: continue
                d = json.loads(line); kind = d.get("payload", {}).get("event", {}).get("kind", "")
                if kind in ("inbox_item_queued", "inbox_item_drained"):
                    got.add((f"{datetime.datetime.fromtimestamp(d['recorded_at'] / 1e6):%H:%M:%S}", kind[11:], "first" if d["stream"]["id"] == FIRST else "other"))
        say("END", m, *sorted(got) or ["nothing"])
def discarded(): return sum(f.read_text(errors="replace").count("discarded_by_session_switch") for f in (HOME / ".local/share/muse/sessions").glob("*/*/*/*/session.jsonl"))
def clear_case():
    global FIRST
    FIRST = its_map()["claude_session_id"]; hello = "Say hello in one line, after you did what Brigade asked for."
    long(); queued = sends("queued", 3); time.sleep(8); say("read before:", sum(n > 0 for n in times(queued).values()))
    if a.case == "clear": tmux("send-keys", "-t", "live", "Escape"); time.sleep(5)  # Muse clears nothing while a turn runs.
    else: kills("one"); time.sleep(8); tmux("kill-server"); starts(FIRST); time.sleep(5)
    say("read before /clear:", sum(n > 0 for n in times(queued).values()))
    types("/clear"); time.sleep(8); screen("cleared"); say("items that Muse discarded:", discarded()); types(hello)
    new = until(lambda: (lambda m: m if m and m["claude_session_id"] != FIRST else None)(its_map()), 90, 2) or stop("no new conversation")
    say("cleared: it is the same session of the team:", new["brigade_session_id"] == target)
    time.sleep(75); screen("new"); say("in the new conversation, read:", times(queued))
    second = sends("second", 1); time.sleep(25)
    kills("two"); time.sleep(8); tmux("kill-server"); starts(FIRST); types(hello); time.sleep(100); screen("back")
    back = its_map(); say("back in the first conversation:", bool(back) and back["claude_session_id"] == FIRST, "- the same session of the team:", bool(back) and back["brigade_session_id"] == target)
    last = sends("last", 1); time.sleep(25); where(queued + second + last); say("ALL", times(first + queued + second + last))

sleeper, target, kept = None, "", {}
def host(*words): return subprocess.run([a.host, *map(str, words)], cwd=HOME / "checkout", env=env_of(HOME) | ({"GROK_HOME": str(REAL / ".grok")} if a.host == "grok" else {}), capture_output=True, text=True, timeout=120)
try:
    member(HOME); FILES.mkdir()
    (HOME / "checkout" / WAIT).write_text("sleep 90\n")
    for f in [REAL / ".config/muse/settings.json", REAL / ".config/muse/trust.json"] if a.host == "muse" else [REAL / ".grok/config.toml", REAL / ".grok/trusted_folders.toml"]:
        kept[f] = f.read_bytes() if f.exists() else None
    if a.host == "muse":
        (HOME / "Library").mkdir(); (HOME / "Library/Keychains").symlink_to(REAL / "Library/Keychains"); (HOME / ".config/muse").symlink_to(REAL / ".config/muse")
    say(host("--version").stdout.strip(), "|", run(HOME, "version").stdout.split("\n")[0])
    secret = OUT / "join.secret"
    made = run(HOME, "team", "create", "--adapter", "fs", "--url", "http://127.0.0.1:9", "--key", "none", "--name", RIG, "--label", "live@e24.invalid", "--secret-file", secret)
    if made.returncode: stop(f"team create: {(made.stdout + made.stderr)[:400]}")
    sleeper = subprocess.Popen(["sleep", "7200"])
    as_session("hook", "session-start", stdin=json.dumps({"session_id": "e24-sender", "cwd": str(HOME / "checkout"), "hook_event_name": "SessionStart", "transcript_path": "/never/read.jsonl", "source": "startup"}))
    for words in ((["plugins", "install", a.package.absolute(), "--scope", "user"], ["plugins", "approve", "brigade"]) if a.host == "muse" else (["plugin", "install", a.package.absolute(), "--trust"], ["plugin", "enable", "brigade"])):
        got = host(*words); say(" ".join(map(str, words[:2])), "exit", got.returncode, (got.stdout + got.stderr)[-200:].replace("\n", " ") if got.returncode else "")
    starts(); types("Say hello in one line, after you did what Brigade asked for.")
    now = until(its_map, 90, 2) or stop("it did not register: " + str(screen("start") and OUT / "screen-start.txt"))
    target = now["brigade_session_id"]; say("the live session is registered"); time.sleep(60); screen("armed")
    result("idle", first := sends("idle", 1), 120)
    if a.case != "walk": clear_case()
    else:
        long()
        waiting = sends("waiting", 5); time.sleep(8); say("read before the kill:", sum(n > 0 for n in times(waiting).values()))
        m = kills("killed"); time.sleep(2); dead = sends("dead", 2); resumes("killed", m)
        after = sends("after", 1); result("killed", first + waiting + dead + after, 180)
        long(); quick = sends("quick", 3); time.sleep(8); m = kills("quick"); resumes("quick", m, 0); result("quick", quick, 180)
        m = kills("again"); resumes("again", m); last = sends("last", 1)
        result("again", first + waiting + dead + after + quick + last, 120)
        # Messages that only Brigade's file holds: the monitor's follower is stopped first, so Muse has not queued them.
        if a.host == 'muse':
            long(); mine = f"{BRIGADE} inbox follow"
            pids = subprocess.run(["pgrep", "-f", mine], capture_output=True, text=True).stdout.split(); [os.kill(int(p), signal.SIGTERM) for p in pids]
            say("followers stopped:", len(pids)); unread = sends("unread", 3); time.sleep(8); say("read before the kill:", sum(n > 0 for n in times(unread).values()))
            m = kills("unread"); time.sleep(4); fresh = sends("new", 1); resumes("unread", m)
            result("unread", unread + fresh, 120); say("ALL", times(first + waiting + dead + after + quick + last + unread + fresh))
        else: say('ALL', times(first + waiting + dead + after + quick + last))
finally:
    # Each step by itself, so that one that fails keeps none of the others back.
    def ends_live():
        m = its_map() if HOME.exists() else None
        if m: os.kill(pid_of(m), signal.SIGTERM)
    def ends_tmux(): time.sleep(3); tmux("kill-server")
    def takes_out():
        if a.host == "grok": say("plugin uninstall exit", host("plugin", "uninstall", "brigade", "--confirm").returncode)
        else: [f.unlink() for f in (HOME / "Library/Keychains", HOME / ".config/muse") if f.is_symlink()]
    def puts_back(f, was):
        if was is None:
            if f.exists(): say("left, made by the run:", f)
        elif not f.exists() or f.read_bytes() != was: f.write_bytes(was); say("put back:", f.name)
    def ends_watchers():
        for f in (HOME / ".local/state/brigade/watchers").glob("*.json"):
            try: os.kill(json.loads(f.read_text())["pid"], signal.SIGTERM)
            except (OSError, KeyError, ValueError): pass
    for step, *of in ((ends_live,), (ends_tmux,), (takes_out,), *((puts_back, f, was) for f, was in kept.items()), (ends_watchers,)):
        try: step(*of)
        except Exception as why: say("NOT DONE:", step.__name__, *of[:1], type(why).__name__, "- look at it by hand")
    if sleeper: sleeper.kill()
    say("left:", OUT, *(["and the run's sessions under ~/.grok/sessions, in the folder named for its checkout"] if a.host == "grok" else []))
