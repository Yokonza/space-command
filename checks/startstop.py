"""Start and stop the built app 20 times, then its idle memory three times (r32c, PERF-001).
py -3.14 -I checks/startstop.py <space-command.exe> [starts] [memory runs]
Each start has its own data folder (SC_APP_DATA) and --tray, so no window opens and nothing acts. Stop is by PID:
our own process tree only. Checks: the stop ends in time, no process of the tree is left, the next start is not
refused (the acting lock), and no temp or lock file is left. Memory: private bytes after 60 s idle, WebView2 apart."""
import ctypes, os, shutil, subprocess, sys, tempfile, time
from ctypes import wintypes as W
from pathlib import Path

import psutil

EXE = Path(sys.argv[1])
STARTS = int(sys.argv[2]) if len(sys.argv) > 2 else 20
RUNS = int(sys.argv[3]) if len(sys.argv) > 3 else 3
TEMP = Path(tempfile.gettempdir())


def temp_names():
    return {p.name for p in TEMP.iterdir() if p.name.lower().startswith(("sc-", "space", "sc_"))}


def titles(pid):
    """Visible window titles of one process (a refused start shows "Space Command" with "already running")."""
    u, out = ctypes.WinDLL("user32"), []

    @ctypes.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)
    def each(h, _):
        p = W.DWORD()
        u.GetWindowThreadProcessId(h, ctypes.byref(p))
        if p.value == pid and u.IsWindowVisible(h):
            b = ctypes.create_unicode_buffer(200)
            u.GetWindowTextW(h, b, 200)
            out.append(b.value)
        return True

    u.EnumWindows(each, 0)
    return out


def others(mine):
    """Other programs that may hold the desktop's one acting lock: app copies and app test runs not started here."""
    names = ("space-command", "space_command", "mcp-", "headless-")
    found = psutil.process_iter(["pid", "name", "exe"])
    return sorted({f"{q.info['pid']} {q.info['exe']}" for q in found if q.info["pid"] not in mine and (q.info["name"] or "").lower().startswith(names)})


def start(data):
    env = {**os.environ, "SC_APP_DATA": str(data)}
    return subprocess.Popen([str(EXE), "--tray"], env=env, cwd=str(data))


def tree(pid):
    try:
        root = psutil.Process(pid)
        return [root, *root.children(recursive=True)]
    except psutil.NoSuchProcess:
        return []


def stop(p):
    procs = tree(p.pid)
    t0 = time.time()
    for q in procs:
        try:
            q.kill()
        except psutil.NoSuchProcess:
            pass
    gone, alive = psutil.wait_procs(procs, timeout=15)
    return time.time() - t0, alive


def startstop():
    before = temp_names()
    slowest, bad, ours, refused = 0.0, [], set(), []
    for i in range(STARTS):
        data = Path(tempfile.mkdtemp(prefix="r32c-ss-"))
        p = start(data)
        time.sleep(6)
        if p.poll() is not None:
            bad.append(f"start {i + 1} ended by itself with code {p.returncode} (refused or handed off)")
            shutil.rmtree(data, ignore_errors=True)
            continue
        for _ in range(30):  # up means its children are there; a slow start gets 15 s more
            if len(tree(p.pid)) > 1:
                break
            time.sleep(0.5)
        kids = [q.name() for q in tree(p.pid)[1:]]
        ours |= {q.pid for q in tree(p.pid)}
        if not kids:
            # The desktop has one acting lock; another program on this PC held it (the app said "already running").
            refused.append((i + 1, titles(p.pid), others({q.pid for q in tree(p.pid)})))
        took, alive = stop(p)
        slowest = max(slowest, took)
        if alive:
            bad.append(f"start {i + 1}: left {[q.name() for q in alive]}")
        left = [str(f.relative_to(data)) for f in data.rglob("*") if f.suffix in (".tmp", ".part", ".lock", ".pid")]
        if left:
            bad.append(f"start {i + 1}: left files {left}")
        time.sleep(1)  # let Windows close handles before the data folder goes
        shutil.rmtree(data, ignore_errors=True)
        print(f"start {i + 1}: up with children {kids}, stopped in {took:.2f} s", flush=True)
    new = [n for n in temp_names() - before if any(str(pid) in n for pid in ours)]
    print(f"refused while another program held the acting lock: {refused or 'none'}")
    print(f"slowest stop {slowest:.2f} s; problems: {bad or 'none'}; new temp entries of ours: {sorted(new) or 'none'}")


def memory():
    for r in range(RUNS):
        data = Path(tempfile.mkdtemp(prefix="r32c-mem-"))
        p = start(data)
        time.sleep(60)
        rows = []
        for q in tree(p.pid):
            try:
                if q.name().lower() != "msedgewebview2.exe":
                    rows.append((q.name(), q.memory_full_info().private / 1048576))
            except (psutil.NoSuchProcess, psutil.AccessDenied):
                pass
        web = sum(q.memory_full_info().private for q in tree(p.pid) if q.name().lower() == "msedgewebview2.exe") / 1048576
        stop(p)
        time.sleep(1)
        shutil.rmtree(data, ignore_errors=True)
        split = ", ".join(f"{n} {m:.0f} MB" for n, m in rows)
        print(f"memory run {r + 1}: {sum(m for _, m in rows):.0f} MB ({split}); WebView2 apart: {web:.0f} MB", flush=True)


if __name__ == "__main__":
    startstop()
    memory()
