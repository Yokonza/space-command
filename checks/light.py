"""r36h: how light the built app is: time to the first window (cold = new WebView2 folder, warm = the same folder again),
then processor, graphics and disk use of every process of ours while it sits idle, with the character shown or hidden.
python -I checks/agents.py --turn-app py -3.14 -I checks/light.py <space-command.exe> <shown|hidden> <idle minutes>
Its own temp data folders; no brain, nothing is asked, nothing acts. Takes the screen turn (it opens our window).
Graphics: Windows' "GPU Engine" counters of our processes. Stop is by PID of our own tree."""
import ctypes, json, os, subprocess, sys, tempfile, time
from ctypes import wintypes as W
from pathlib import Path

import psutil

sys.path.insert(0, str(Path(__file__).parent))
from agents import wait_turn  # noqa: E402

u = ctypes.WinDLL("user32")
EACH = ctypes.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)


def visible_main(pid):
    """A visible top-level window titled 'Space Command' of our process."""
    found = []

    def each(h, _):
        p = W.DWORD()
        u.GetWindowThreadProcessId(h, ctypes.byref(p))
        t = ctypes.create_unicode_buffer(64)
        u.GetWindowTextW(h, t, 64)
        if p.value == pid and u.IsWindowVisible(h) and t.value == "Space Command":
            found.append(h)
        return True

    u.EnumWindows(EACH(each), 0)
    return found[0] if found else None


def tree(pid):
    try:
        return [psutil.Process(pid), *psutil.Process(pid).children(recursive=True)]
    except psutil.NoSuchProcess:
        return []


def start(exe, data, hide):
    (data / "app").mkdir(parents=True, exist_ok=True)
    (data / "app/settings.json").write_text(json.dumps({"first_run": False, "settings_rev": 5,
                                                        "settings": {"overlay": {"hide_when_idle": hide}}}))
    env = {**os.environ, "SC_APP_DATA": str(data / "app"), "SC_HANDS_DATA": str(data / "hands"), "WEBVIEW2_USER_DATA_FOLDER": str(data / "web")}
    t = time.perf_counter()
    app = subprocess.Popen([exe], env=env, cwd=Path(exe).parent)
    while not visible_main(app.pid):
        if app.poll() is not None or time.perf_counter() - t > 60:
            stop(app)
            sys.exit(f"no window: exit {app.poll()}")
        time.sleep(0.02)
    took = time.perf_counter() - t
    time.sleep(2)
    if len(tree(app.pid)) < 3:  # only its "busy" note: another copy (another AI's test) holds the acting lock
        stop(app)
        return None, took
    return app, took


def start_free(exe, data, hide):
    for _ in range(30):
        wait_turn()
        app, took = start(exe, data, hide)
        if app:
            return app, took
        time.sleep(20)
    sys.exit("another Space Command held the acting lock for 10 minutes")


def stop(app):
    procs = tree(app.pid)
    for p in procs:
        try:
            p.kill()
        except psutil.NoSuchProcess:
            pass
    psutil.wait_procs(procs, timeout=10)


def gpu(pids):
    """Summed 3D/graphics engine use (%) of these processes, one 5 s sample."""
    ps = "(Get-Counter '\\GPU Engine(*)\\Utilization Percentage' -SampleInterval 5 -MaxSamples 1).CounterSamples | " \
         "ForEach-Object { $_.InstanceName + '=' + $_.CookedValue }"
    out = subprocess.run(["powershell", "-NoProfile", "-Command", ps], capture_output=True, text=True).stdout
    total = 0.0
    for line in out.splitlines():
        name, _, v = line.rpartition("=")
        if any(f"pid_{p}_" in name for p in pids):
            total += float(v or 0)
    return total


def snapshot(app):
    out = {}
    for p in tree(app.pid):
        try:
            with p.oneshot():
                c, m, io = p.cpu_times(), p.memory_info(), p.io_counters()
                kind = next((a[7:] for a in p.cmdline() if a.startswith("--type=")), "")
                out[p.pid] = (f"{p.name()} {kind}".strip(), c.user + c.system, m.private / 2**20, io.write_bytes)
        except psutil.NoSuchProcess:
            pass
    return out


def changed(data, since):
    """Files in our data folders written after `since`: count and their bytes (disk writes, not pipe traffic)."""
    n = size = 0
    for f in data.rglob("*"):
        try:
            st = f.stat()
        except OSError:
            continue
        if f.is_file() and st.st_mtime >= since:
            n, size = n + 1, size + st.st_size
    return n, size


def main():
    exe, mode, minutes = sys.argv[1], sys.argv[2], float(sys.argv[3])
    data = Path(tempfile.mkdtemp(prefix="sc-light-"))
    app, cold = start_free(exe, data, mode == "hidden")
    stop(app)
    time.sleep(3)
    app, warm = start_free(exe, data, mode == "hidden")
    print(f"first window: cold {cold:.2f} s, warm {warm:.2f} s", flush=True)
    try:
        # the main window is put away, as after a person closes it; then idle
        u.PostMessageW(visible_main(app.pid), 0x0010, 0, 0)  # WM_CLOSE to our own window: it hides, never quits
        time.sleep(60)
        a, t0, wall = snapshot(app), time.perf_counter(), time.time()
        g = []
        while time.perf_counter() - t0 < minutes * 60:
            g.append(gpu(list(a)))
            time.sleep(25)
        b, secs = snapshot(app), time.perf_counter() - t0
        rows = []
        for pid, (name, cpu, mem, wr) in b.items():
            c0, w0 = (a[pid][1], a[pid][3]) if pid in a else (0, 0)
            rows.append(f"{name} {pid}: cpu {100 * (cpu - c0) / secs:.2f} % of a core, private {mem:.0f} MB, io writes {(wr - w0) / 2**20 * 3600 / secs:.1f} MB/h")
        print(f"{mode}, idle {secs / 60:.0f} min, graphics mean {sum(g) / max(len(g), 1):.2f} % max {max(g, default=0):.2f} %", flush=True)
        print("\n".join(sorted(rows)), flush=True)
        n, size = changed(data, wall)
        print(f"files written in our data folders while idle: {n}, {size / 2**20:.2f} MB (IO writes above include pipes)", flush=True)
    finally:
        stop(app)


if __name__ == "__main__":
    main()
