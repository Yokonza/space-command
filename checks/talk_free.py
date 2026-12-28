"""r33c: talk to it freely, with the release build, our own profile, a sound file as the microphone and a real tap of
Right Ctrl. The profile is the owner's old one (Hold, Ctrl+Alt+Space, replies silent, Moonshine tiny, Ollama), so it
also shows the one-time move. Our app only; the tap is a Right Ctrl, which does nothing in other windows.
python -I checks/agents.py --turn-app py -3.14 -I checks/talk_free.py <space-command.exe> <sc-voice-cli.exe> <moonshine dir> <shots>"""
import ctypes, json, os, shutil, subprocess, sys, tempfile, threading, time
from http.server import ThreadingHTTPServer
from pathlib import Path

EXE, CLI, MOON, SHOTS = (Path(a) for a in sys.argv[1:5])
sys.argv = [sys.argv[0], str(EXE), str(SHOTS)]
sys.path.insert(0, str(Path(__file__).parent))
import first_ten as ft  # noqa: E402  the fake Ollama, the start that waits for other copies, the page steps

ROOT = Path(__file__).resolve().parent.parent


def tap(gap=0.0):
    """Right Ctrl down and up, as a person taps it (extended key, not marked as ours)."""
    u = ctypes.windll.user32
    for up in (0, 2):
        u.keybd_event(0xA3, 0x1D, 1 | up, 0)
        time.sleep(0.06)
    time.sleep(gap)


def watch(secs):
    w = subprocess.Popen(["node", ROOT / "checks/talk_free.mjs", str(ft.PORT), str(secs)], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, encoding="utf-8")
    while w.stderr.readline().strip() != "watching":
        pass
    return w


def result(w, name):
    out = json.loads(w.communicate(timeout=300)[0].strip().splitlines()[-1])
    print(f"{name}: {json.dumps(out)[:1500]}", flush=True)
    return out


def profile(data, hold=False):
    models = data / "models"
    shutil.copytree(MOON, models / "moonshine-tiny-int8")
    app = data / "app"
    app.mkdir(parents=True)
    old = {"first_run": False, "models_dir": str(models), "roles": {"hear": "moonshine-tiny-int8", "speak": "windows-voices", "brain": None},
           "downloads": {"moonshine-tiny-int8": {"done": 1, "total": 1, "status": "ready"}},
           "settings": {"voice": {"mode": "hold", "speak_replies": False}, "keys": {"talk": "ctrl+alt+space"}}}
    if hold:  # a profile already moved, where the person chose Hold: a tap is too short to hear anything
        old |= {"settings_rev": 5, "settings": {"voice": {"mode": "hold", "speak_replies": True}, "keys": {"talk": "rightctrl"}}}
    (app / "settings.json").write_text(json.dumps(old), encoding="utf-8")
    wav = data / "two.wav"
    subprocess.run([str(CLI), "tts", "windows", str(wav), "What is two plus two?"], check=True, capture_output=True)
    return wav


PARAKEET = Path("F:/sc-voice-models/parakeet-tdt-0.6b-v3-int8/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8")


def mem_mb(p):
    """Private memory of the whole app: space-command, Hands, WebView2 and every other child."""
    import psutil
    try:
        procs = [psutil.Process(p.pid), *psutil.Process(p.pid).children(recursive=True)]
    except psutil.NoSuchProcess:
        return 0
    total = 0
    for q in procs:
        try:
            total += q.memory_full_info().private
        except psutil.Error:
            pass
    return total // 2**20


def front_is_ours(p):
    """Brings our own main window to the front; True only when the window in front is ours."""
    import psutil
    u = ctypes.windll.user32
    pids = {p.pid, *(q.pid for q in psutil.Process(p.pid).children(recursive=True))}
    found = []

    @ctypes.WINFUNCTYPE(ctypes.c_bool, ctypes.c_void_p, ctypes.c_void_p)
    def each(h, _):
        pid = ctypes.c_ulong()
        u.GetWindowThreadProcessId(h, ctypes.byref(pid))
        n = ctypes.create_unicode_buffer(200)
        u.GetWindowTextW(h, n, 200)
        if pid.value in pids and u.IsWindowVisible(h) and n.value == "Space Command":
            found.append(h)
        return True

    u.EnumWindows(each, 0)
    for h in found:
        u.SetForegroundWindow(h)
    time.sleep(0.5)
    pid = ctypes.c_ulong()
    u.GetWindowThreadProcessId(u.GetForegroundWindow(), ctypes.byref(pid))
    return pid.value in pids


def esc_twice():
    u = ctypes.windll.user32
    for _ in range(2):
        u.keybd_event(0x1B, 0x01, 0, 0)
        time.sleep(0.05)
        u.keybd_event(0x1B, 0x01, 2, 0)
        time.sleep(0.25)


def full(data, server):
    """Point 5: own Parakeet and Piper folders, memory, Escape twice, the two-minute stop, then two taps."""
    models = data / "models"
    piper = models / "my-piper"
    shutil.copytree(Path(os.path.expandvars("%LOCALAPPDATA%/SpaceCommand/models/piper-lessac-medium")), piper)
    shutil.copytree(MOON, models / "moonshine-tiny-int8")  # one download of ours: free talk needs its sentence detector
    app = data / "app"
    app.mkdir(parents=True)
    st = {"first_run": False, "settings_rev": 5, "models_dir": str(models), "roles": {"hear": str(PARAKEET), "speak": str(piper), "brain": None},
          "settings": {"voice": {"mode": "hands_free", "speak_replies": True}, "keys": {"talk": "rightctrl"}}}
    (app / "settings.json").write_text(json.dumps(st), encoding="utf-8")
    wav = data / "two.wav"
    subprocess.run([str(CLI), "tts", "windows", str(wav), "What is two plus two?"], check=True, capture_output=True)
    os.environ["SC_VOICE_FILE"] = str(wav)
    p = ft.up(data)
    ft.ui("connect", f"http://127.0.0.1:{server.server_port}")
    print(f"memory, idle: {mem_mb(p)} MB", flush=True)
    peak = [0]
    on = [True]

    def sample():
        while on[0]:
            peak[0] = max(peak[0], mem_mb(p))
            time.sleep(0.25)

    threading.Thread(target=sample, daemon=True).start()
    w = watch(25)
    tap()
    result(w, "own Parakeet and Piper folders, one tap")
    on[0] = False
    print(f"memory, peak while hearing, thinking and speaking: {peak[0]} MB (our limit of 1100 is for our own models; Parakeet alone takes about 960)", flush=True)
    if front_is_ours(p):
        w = watch(4)
        esc_twice()
        result(w, "Escape twice while listening")
    else:
        print("Escape twice: skipped, our window could not be brought to the front", flush=True)
    w = watch(140)
    tap()
    result(w, "listening 2 minutes with nothing said")
    tap(0.12)
    tap()
    print(f"two quick taps: the app ended by itself: {ft.ended(p, 8)}", flush=True)


def runs(data, server):
    """20 turns in the built app: 10 x "Stop." (acts at the short pause), 10 x a question (waits the full pause)."""
    out = {}
    for text in ("Stop.", "What is two plus two?"):
        wav = data / f"{len(out)}.wav"
        subprocess.run([str(CLI), "tts", "windows", str(wav), text], check=True, capture_output=True)
        os.environ["SC_VOICE_FILE"] = str(wav)
        p = ft.up(data)
        if not out:
            ft.ui("connect", f"http://127.0.0.1:{server.server_port}")
        ms = []
        for _ in range(10):
            w = watch(6)
            tap()
            r = result(w, f"{text} turn")
            ms.append(r["decision_ms"])
            tap()
            time.sleep(1.5)
        out[text] = ms
        ft.ui("quit")
        ft.ended(p)
    print(f"from the last sound to the decision, ms: {json.dumps(out)}", flush=True)


def main():
    SHOTS.mkdir(parents=True, exist_ok=True)
    server = ThreadingHTTPServer(("127.0.0.1", 0), ft.FakeOllama)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    data = Path(tempfile.mkdtemp(prefix="r33c-talk-"))
    try:
        if os.environ.get("R33L_FULL") == "1":
            return full(data, server)
        if os.environ.get("R33L_RUNS") == "1":
            profile(data, True)
            st = json.loads((data / "app" / "settings.json").read_text())
            st["settings"] = {"voice": {"mode": "hands_free", "speak_replies": True}, "keys": {"talk": "rightctrl"}}
            (data / "app" / "settings.json").write_text(json.dumps(st))
            return runs(data, server)
        hold = "--hold" in sys.argv[3:] or os.environ.get("R33C_HOLD") == "1"
        os.environ["SC_VOICE_FILE"] = str(profile(data, hold))
        p = ft.up(data)
        ft.ui("connect", f"http://127.0.0.1:{server.server_port}")
        if hold:
            w = watch(6)
            tap()
            result(w, "hold mode, a tap")
            ft.ui("quit")
            print(f"quit ended: {ft.ended(p)}", flush=True)
            return None
        w = watch(25)
        t = time.time()
        tap()
        print(f"tapped Right Ctrl once at +{time.time() - t:.2f} s", flush=True)
        r = result(w, "one tap: free talk")
        w = watch(4)
        tap()
        result(w, "second tap: stops listening")
        time.sleep(1)
        tap(0.12)
        tap()
        print(f"two quick taps: the app ended by itself: {ft.ended(p, 8)}", flush=True)
        return r
    finally:
        server.shutdown()
        time.sleep(1)
        shutil.rmtree(data, ignore_errors=True)


if __name__ == "__main__":
    main()
