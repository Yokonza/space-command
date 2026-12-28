"""Soak: the real app for hours with its own temp data folder, a request every 20-40 s, a sample every 60 s.
python checks/soak.py <release dir with space-command.exe, testwin.exe> <minutes> <out folder>
Brains: Ollama qwen3.5:4b on 127.0.0.1:11500 (a test server, never 11434) and Claude Code haiku, switched every 30 min.
Control stays in Guide (nothing acts); only for our own testwin "SC Bench" is it set to Act for one request, after the
person has been idle (agents.wait_quiet). The wav is a harmless sentence.
Writes samples.jsonl, requests.jsonl, app.out/app.err and a summary to <out folder>."""
import json, os, random, subprocess, sys, tempfile, threading, time, wave
from pathlib import Path

import psutil

sys.path.insert(0, str(Path(__file__).parent))
from agents import children, wait_quiet, wait_turn  # noqa: E402
from theirs import shut_out  # noqa: E402

ROOT, PORT = Path(__file__).resolve().parent.parent, 9391
EXE, MINUTES, OUT = Path(sys.argv[1]), float(sys.argv[2]), Path(sys.argv[3])
BRAINS = ["ollama:qwen3.5:4b", "claude-code:haiku"]
WAV = Path("D:/build/models/voice/test-sentences/29-kokoro-2.wav")
OUT.mkdir(parents=True, exist_ok=True)


def ui(step, arg=None, timeout=400):
    p = subprocess.run(["node", ROOT / "checks/installed_ui.mjs", str(PORT), step, *([arg] if arg else [])], capture_output=True, text=True, encoding="utf-8", timeout=timeout)
    try:
        return json.loads(p.stdout.strip().splitlines()[-1])
    except (IndexError, json.JSONDecodeError):
        return {"fail": (p.stderr or p.stdout)[-300:]}


def call(cmd, **a):
    return ui("call", json.dumps([cmd, a]), timeout=60)


def tree(pid):
    try:
        return [psutil.Process(pid), *psutil.Process(pid).children(recursive=True)]
    except psutil.NoSuchProcess:
        return []


def size(d):
    d = Path(d)
    return d.stat().st_size if d.is_file() else sum(f.stat().st_size for f in d.rglob("*") if f.is_file()) if d.exists() else 0


def sample(app, data, t0):
    procs = []
    for p in tree(app.pid):
        try:
            with p.oneshot():
                m = p.memory_full_info() if p.pid == app.pid else p.memory_info()
                procs.append({"pid": p.pid, "name": p.name(), "ws": m.rss >> 20, "priv": m.private >> 20, "handles": p.num_handles(), "threads": p.num_threads()})
        except psutil.Error:
            pass
    hist = sum(size(f) for f in (data / "app").glob("*") if f.name != "web") if (data / "app").exists() else 0
    return {"min": round((time.time() - t0) / 60, 1), "procs": procs, "history_b": hist, "journal_b": size(data / "hands" / "journal"), "hands_b": size(data / "hands")}


def wrapped(win):
    return any("Wrap" in t and on == 1 for _, t, on in children(win))


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    data = Path(tempfile.mkdtemp(prefix="sc-soak-"))
    (data / "app" / "vault").mkdir(parents=True)
    (data / "app/settings.json").write_text(json.dumps({
        "first_run": False, "roles": {"brain": BRAINS[0]}, "fields": {"ollama": {"server": "http://127.0.0.1:11500"}},
        "connections": {"ollama": {"status": "connected", "message": ""}, "claude-code": {"status": "connected", "message": ""}},
        "models_dir": "D:/build/models",
        "settings": {"control": {"mode": "guide", "trust": "serious", "takeover": False, "blocked": [], "max_steps": 25},
                     "memory": {"vault": str(data / "app" / "vault")}, "general": {"light": "off"}}}))
    env = {**os.environ, "SC_APP_DATA": str(data / "app"), "SC_HANDS_DATA": str(data / "hands"), "SC_VOICE_FILE": str(WAV),
           "WEBVIEW2_USER_DATA_FOLDER": str(data / "web"), "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS": f"--remote-debugging-port={PORT}"}
    wait_turn()
    shut_out(data / "app/settings.json")
    app = subprocess.Popen([EXE / "space-command.exe"], env=env, cwd=EXE, stdout=open(OUT / "app.out", "w"), stderr=open(OUT / "app.err", "w"))
    t0, stop_all, samples, reqs = time.time(), threading.Event(), open(OUT / "samples.jsonl", "w"), open(OUT / "requests.jsonl", "w", encoding="utf-8")

    def sampler():
        while not stop_all.wait(0 if not samples.tell() else 60):
            samples.write(json.dumps(sample(app, data, t0)) + "\n")
            samples.flush()

    time.sleep(20)
    threading.Thread(target=sampler, daemon=True).start()
    kept = {p.pid for p in tree(app.pid)}  # steady children: Hands, WebView2

    def log(kind, text, r, **more):
        rec = {"min": round((time.time() - t0) / 60, 1), "kind": kind, "text": text, "ms": r.get("ms"), "reply": (r.get("replies") or [r.get("fail") or r.get("ok")])[-1:], "errors": r.get("errors"), **more}
        reqs.write(json.dumps(rec, ensure_ascii=False) + "\n")
        reqs.flush()
        print(json.dumps(rec, ensure_ascii=False)[:300], flush=True)

    def strays():
        """Processes under the app that were not there at the start and outlive a request by 10 s."""
        time.sleep(10)
        return [f"{p.name()}:{p.pid}" for p in tree(app.pid) if p.pid not in kept]

    def act(text):
        # A fresh window comes to the front by itself; Act only for this one request.
        win = subprocess.Popen([EXE / "testwin.exe", "SC Bench", str(data), "--form", "--front"], stdout=subprocess.PIPE, text=True)
        try:
            handle = int(win.stdout.readline())
            wait_quiet()
            call("set", path="control.mode", value="act")
            r = ui("ask", text)
            call("set", path="control.mode", value="guide")
            log("act", text, r, window_ok=wrapped(handle), strays=strays())
        finally:
            win.kill()
            win.wait()

    act("Turn on Wrap lines in SC Bench.")
    log("save", "save that as a routine called Bench Wrap", ui("ask", "save that as a routine called Bench Wrap"))
    n, brain, switched = 0, 0, time.time()
    try:
        while time.time() - t0 < MINUTES * 60 and app.poll() is None:
            n += 1
            if time.time() - switched > 30 * 60:
                brain, switched = 1 - brain, time.time()
                log("brain", BRAINS[brain], call("choose", role="brain", id=BRAINS[brain]))
            if n % 10 == 0:
                out = {}
                t = threading.Thread(target=lambda: out.update(ui("ask", "Write a 400 word story about a lighthouse keeper.")))
                t.start()
                time.sleep(random.uniform(3, 8))
                s = call("stop")
                t.join()
                log("stop", "story, then Stop", {**out, "stop": s}, strays=strays())
            elif n % 15 == 0:
                secs = (lambda w: w.getnframes() / w.getframerate())(wave.open(str(WAV)))
                r1 = call("talk", down=True)
                time.sleep(secs + 0.3)
                r2 = call("talk", down=False)
                time.sleep(20)
                log("voice", WAV.name, {"ok": [r1.get("ok"), r2.get("ok")], "fail": r1.get("fail") or r2.get("fail"), "errors": (r1.get("errors") or []) + (r2.get("errors") or [])},
                    history=call("history", query="").get("ok", [None])[:1])
            elif n % 7 == 0:
                act("run Bench Wrap")
            else:
                text = random.choice(["What is 17 times 3?", "Name the capital of Japan in one word.", f"remember that soak note {n} is blue",
                                      "what do you remember", "forget that", "Give me one short tip for sleeping well."])
                log("ask", text, ui("ask", text))
            time.sleep(random.uniform(20, 40))
    finally:
        procs = tree(app.pid)
        log("quit", "menu quit", ui("menu", "quit"))
        gone, alive = psutil.wait_procs(procs, timeout=15)
        log("end", "after quit", {"ok": {"exit": app.poll(), "left": [f"{p.name()}:{p.pid}" for p in alive]}})
        stop_all.set()
        for p in alive:
            p.kill()
        quit_log = Path(tempfile.gettempdir()) / "SpaceCommand-quit.log"
        print("data folder:", data, "quit log tail:", quit_log.read_text()[-400:] if quit_log.exists() else "")


if __name__ == "__main__":
    main()
