"""Memory of the app and all its child processes (brain, hands, WebView2): idle, Light mode idle, during a real request, after it.
python checks/memory.py "<install dir or release dir>/space-command.exe" [normal] [light]
Uses its own temp data folder (brain: Claude Code haiku), never the person's. Light mode comes from SC_FAKE_RAM_MB=4096.
SC_MODELS_DIR=<folder with voice models> also loads hearing (and speaking) from there."""
import json, os, subprocess, sys, tempfile, threading, time
from pathlib import Path

import psutil

sys.path.insert(0, str(Path(__file__).parent))
from agents import wait_turn  # noqa: E402

ROOT, PORT = Path(__file__).resolve().parent.parent, 9382
EXE = Path(sys.argv[1])
rows = []


def ui(step, arg=None):
    p = subprocess.run(["node", ROOT / "checks/installed_ui.mjs", str(PORT), step, *([arg] if arg else [])], capture_output=True, text=True, encoding="utf-8", timeout=400)
    try:
        return json.loads(p.stdout.strip().splitlines()[-1])
    except (IndexError, json.JSONDecodeError):
        return {"fail": (p.stderr or p.stdout)[-300:]}


def sample(pid):
    try:
        procs = [psutil.Process(pid), *psutil.Process(pid).children(recursive=True)]
    except psutil.NoSuchProcess:
        return 0, 0, 0
    ws = priv = n = 0
    for p in procs:
        try:
            m = p.memory_info()
            ws, priv, n = ws + m.rss, priv + m.private, n + 1
        except psutil.NoSuchProcess:
            pass
    return n, ws / 2**20, priv / 2**20


def row(name, s):
    rows.append((name, *s))
    print(f"{name}: {s[0]} processes, working set {s[1]:.0f} MB, private {s[2]:.0f} MB", flush=True)


def run(label, data, extra, ask=None):
    env = {**os.environ, **extra, "SC_APP_DATA": str(data / "app"), "SC_HANDS_DATA": str(data / "hands"), "WEBVIEW2_USER_DATA_FOLDER": str(data / "web"), "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS": f"--remote-debugging-port={PORT}"}
    wait_turn()
    app = subprocess.Popen([EXE], env=env, cwd=EXE.parent)
    try:
        time.sleep(60)
        if app.poll() is not None:
            sys.exit(f"{label}: the app ended with {app.returncode} (another copy running?)")
        row(f"{label}: idle 60 s after start", sample(app.pid))
        if ask:
            out, peak = {}, (0, 0, 0)
            t = threading.Thread(target=lambda: out.update(ui("ask", ask)))
            t.start()
            while t.is_alive():
                s = sample(app.pid)
                peak = max(peak, s, key=lambda x: x[2])
                time.sleep(0.5)
            row(f"{label}: during \"{ask}\" (peak)", peak)
            print("reply:", (out.get("replies") or [out.get("fail")])[-1], f"in {out.get('ms')} ms", flush=True)
            time.sleep(30)
            row(f"{label}: 30 s after the reply", sample(app.pid))
    finally:
        procs = [psutil.Process(app.pid), *psutil.Process(app.pid).children(recursive=True)] if app.poll() is None else []
        ui("menu", "quit")
        psutil.wait_procs(procs, timeout=10)
        for p in procs:
            p.is_running() and p.kill()


def main():
    data = Path(tempfile.mkdtemp(prefix="sc-memory-"))
    (data / "app").mkdir()
    # Setup already done, Claude Code (haiku) thinks: the same state the first-run setup leaves.
    (data / "app/settings.json").write_text(json.dumps({"first_run": False, "roles": {"brain": "claude-code:haiku"}, "connections": {"claude-code": {"status": "connected", "message": ""}}, "settings": {"general": {"light": "auto"}}, **({"models_dir": os.environ["SC_MODELS_DIR"]} if "SC_MODELS_DIR" in os.environ else {})}))
    which = sys.argv[2:] or ["normal", "light"]  # one of them alone: python checks/memory.py <exe> light
    "normal" in which and run("Normal", data, {}, ask="what is 2+2")
    "light" in which and run("Light mode", data, {"SC_FAKE_RAM_MB": "4096"})
    print("\n| State | Processes | Working set MB | Private MB |\n|---|---|---|---|")
    for name, n, ws, priv in rows:
        print(f"| {name} | {n} | {ws:.0f} | {priv:.0f} |")
    import shutil

    shutil.rmtree(data, ignore_errors=True)


main()
