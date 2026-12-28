"""Whole-app memory with voice on (app + Hands + WebView2 + whisper-server): idle, typing, talking, speaking, and after.
python checks/voice_memory.py <release dir with space-command.exe> <models dir> <hear id> <speak id>
Own temp data folder; brain Claude Code haiku (as checks/memory.py); the talk sound is a file (SC_VOICE_FILE), and
replies are spoken at volume 0.05. Touches no window; takes its turn through agents.wait_turn (it plays sound)."""
import json, os, subprocess, sys, tempfile, threading, time, wave
from pathlib import Path

import psutil

sys.path.insert(0, str(Path(__file__).parent))
from agents import wait_turn  # noqa: E402

ROOT, PORT = Path(__file__).resolve().parent.parent, 9393
EXE, MODELS, HEAR, SPEAK = Path(sys.argv[1]), sys.argv[2], sys.argv[3], sys.argv[4]
OURS = {"space-command.exe", "msedgewebview2.exe", "sc-hands.exe", "whisper-server.exe"}
WAV = Path("D:/build/models/voice/test-sentences/29-kokoro-2.wav")


def held():
    import ctypes

    k = ctypes.WinDLL("kernel32")
    m = k.OpenMutexW(0x00100000, False, "Local\\SpaceCommand-acting")
    m and k.CloseHandle(m)
    return bool(m)


def ui(step, arg=None, timeout=400):
    p = subprocess.run(["node", ROOT / "checks/installed_ui.mjs", str(PORT), step, *([arg] if arg else [])], capture_output=True, text=True, encoding="utf-8", timeout=timeout)
    try:
        return json.loads(p.stdout.strip().splitlines()[-1])
    except (IndexError, json.JSONDecodeError):
        return {"fail": (p.stderr or p.stdout)[-300:]}


def sample(pid):
    try:
        procs = [psutil.Process(pid), *psutil.Process(pid).children(recursive=True)]
    except psutil.NoSuchProcess:
        return 0.0, 0.0, 0.0, 0.0
    app = ours = ws = priv = 0
    for p in procs:
        try:
            m = p.memory_info()
            ws, priv = ws + m.rss, priv + m.private
            app += m.private if p.pid == pid else 0
            # Ours: the app, WebView2, Hands, whisper-server. Not ours: the brain (Claude Code's node processes).
            ours += m.private if p.name().lower() in OURS else 0
        except psutil.Error:
            pass
    return ours / 2**20, priv / 2**20, ws / 2**20, app / 2**20


def peak_while(pid, work):
    out, peak = {}, (0.0, 0.0, 0.0, 0.0)
    t = threading.Thread(target=lambda: out.update(work() or {}))
    t.start()
    while t.is_alive():
        peak = max(peak, sample(pid))
        time.sleep(0.1)
    return peak, out


def main():
    data = Path(tempfile.mkdtemp(prefix="sc-voicemem-"))
    (data / "app").mkdir()
    (data / "app/settings.json").write_text(json.dumps({
        "first_run": False, "roles": {"brain": "claude-code:haiku", "hear": HEAR, "speak": SPEAK},
        "connections": {"claude-code": {"status": "connected", "message": ""}}, "models_dir": MODELS,
        # A role counts only for a download the app has checked.
        "downloads": {id: {"done": 1, "total": 1, "status": "ready"} for id in (HEAR, SPEAK) if id != "windows-voices"},
        "settings": {"general": {"light": "off"}, "voice": {"speak_replies": True, "volume": 0.05, "mode": "hold", "language": "en"}}}))
    env = {**os.environ, "SC_APP_DATA": str(data / "app"), "SC_HANDS_DATA": str(data / "hands"), "SC_VOICE_FILE": str(WAV),
           "WEBVIEW2_USER_DATA_FOLDER": str(data / "web"), "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS": f"--remote-debugging-port={PORT}"}
    # Touches no window, so a busy mouse (another copy at work) only delays it 3 min; the acting lock always waits.
    for _ in range(20):
        # The turn alone is not enough: a `--run` elsewhere may hold the acting lock, and the app would then
        # wait on its "busy" box at 6 MB (seen 18 Dec).
        wait_turn(limit=180)
        while held():
            time.sleep(5)
        app = subprocess.Popen([EXE / "space-command.exe"], env=env, cwd=EXE)
        time.sleep(5)
        if app.poll() is None:
            break  # else another copy took the desktop lock first: wait for it again
    else:
        sys.exit("The app never got the desktop lock.")
    rows = []

    def row(name, s, note=""):
        rows.append((name, *s, note))
        print(f"{name}: ours {s[0]:.0f} MB, with the brain {s[1]:.0f} MB, working set {s[2]:.0f} MB, space-command.exe {s[3]:.0f} MB {note}", flush=True)

    call = lambda cmd, **a: ui("call", json.dumps([cmd, a]), timeout=60)  # noqa: E731
    try:
        time.sleep(15)
        row("Loaded (models warm, 15 s after start)", sample(app.pid))
        time.sleep(45)
        row("Idle 60 s after start (models dropped)", sample(app.pid))
        call("set", path="voice.speak_replies", value=False)
        p, out = peak_while(app.pid, lambda: ui("ask", "what is 2+2"))
        row("Typing a request (peak, no voice)", p, f"reply in {out.get('ms')} ms")
        call("set", path="voice.speak_replies", value=True)
        time.sleep(40)
        secs = (lambda w: w.getnframes() / w.getframerate())(wave.open(str(WAV)))

        def talk():
            r1 = call("talk", down=True)
            time.sleep(secs + 0.3)
            r2 = call("talk", down=False)
            return {"talk": [r1.get("ok"), r2.get("ok")], "fail": r1.get("fail") or r2.get("fail")}

        p, out = peak_while(app.pid, talk)
        row("Talking (peak, hearing loads)", p, json.dumps(out)[:120])
        p, _ = peak_while(app.pid, lambda: time.sleep(25))
        row("Thinking and speaking the reply (peak)", p)
        time.sleep(40)
        row("40 s after the reply (models dropped)", sample(app.pid))
        hist = call("history", query="").get("ok", [None])[:1]
        print("last turn:", json.dumps(hist, ensure_ascii=False)[:300])
    finally:
        procs = [psutil.Process(app.pid), *psutil.Process(app.pid).children(recursive=True)] if app.poll() is None else []
        ui("menu", "quit")
        psutil.wait_procs(procs, timeout=10)
        for p in procs:
            p.is_running() and p.kill()
    print(f"\n{HEAR} + {SPEAK}\n\n| State | App + WebView2 + Hands private MB | With the brain (Claude Code) MB | Working set MB | space-command.exe private MB | Note |\n|---|---|---|---|---|---|")
    for name, ours, priv, ws, a, note in rows:
        print(f"| {name} | {ours:.0f} | {priv:.0f} | {ws:.0f} | {a:.0f} | {note} |")


main()
