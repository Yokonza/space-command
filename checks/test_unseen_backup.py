"""Screen test: a run killed right after its task leaves the owner's settings on disk, and the next run puts them back
(AGENTS.md "Owner's apps: crash-safe backups"). Opens the app, so only in a screen turn:
python -I checks/agents.py --turn python -I checks/test_unseen_backup.py snip|charmap
Without a screen: python -I checks/test_unseen_backup.py unit (a test registry key, no app)"""
import ctypes, os, subprocess, sys, tempfile, time, winreg
from ctypes import wintypes as W
from pathlib import Path

HERE = Path(__file__).parent
SNIP = Path.home() / "AppData/Local/Packages/Microsoft.ScreenSketch_8wekyb3d8bbwe/Settings"
NAMES = ("settings.dat",)  # never the hive logs (see unseen.PREFS)
EXE = {"snip": "SnippingTool.exe", "charmap": "charmap.exe"}
KEY = r"Software\Microsoft\CharMap"


def state(app):
    """The app's saved settings as they are on disk now."""
    if app == "snip":
        return [(SNIP / n).read_bytes() for n in NAMES]
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER, KEY) as k:
        return sorted(winreg.EnumValue(k, i) for i in range(winreg.QueryInfoKey(k)[1]))


def put(app, saved):
    if app == "snip":
        for n, b in zip(NAMES, saved):
            (SNIP / n).write_bytes(b)
    else:
        with winreg.CreateKey(winreg.HKEY_CURRENT_USER, KEY) as k:
            for n, v, t in saved:
                winreg.SetValueEx(k, n, 0, t, v)


def child(app, step):
    sys.path.insert(0, str(HERE))
    import unseen
    if step == "new":
        return getattr(unseen, "leftovers", lambda: None)()
    h, closers = unseen.open_target(app, None, None)
    if not h:
        return print(f"skip {closers}", flush=True)
    if app == "snip":
        unseen.SnipMode(h).close()  # the task: switch to recording, which Snipping Tool remembers
    else:
        u = ctypes.windll.user32
        u.FindWindowExW.restype = W.HWND
        b = u.FindWindowExW(W.HWND(h), None, "Button", None)
        while b:
            t = ctypes.create_unicode_buffer(64)
            u.GetWindowTextW(b, t, 64)
            if t.value.replace("&", "") == "Advanced view":
                u.SendMessageW(b, 0xF5, 0, 0)  # BM_CLICK: Character Map saves it as it exits
            b = u.FindWindowExW(W.HWND(h), b, "Button", None)
    print("done", unseen.tops()[h][2], flush=True)  # the pid of the app this test started
    time.sleep(120)  # killed here, before any closer runs


def unit(step=None):
    """A run that dies after changing a key; a new process must put the key back and leave no backup."""
    sys.path.insert(0, str(HERE))
    import unseen
    key = r"Software\SpaceCommandTest\unseen-backup"
    unseen.BACKUPS = Path(os.environ["SC_TEST_BACKUPS"]) if step else Path(tempfile.mkdtemp())
    if step == "task":
        unseen.Restore("Test", key=key)
        with winreg.CreateKey(winreg.HKEY_CURRENT_USER, key) as k:
            winreg.SetValueEx(k, "a", 0, winreg.REG_SZ, "task")
            winreg.SetValueEx(k, "b", 0, winreg.REG_DWORD, 1)
        os._exit(1)  # the power cut: no closer runs
    if step == "new":
        return getattr(unseen, "leftovers", lambda: None)()
    with winreg.CreateKey(winreg.HKEY_CURRENT_USER, key) as k:
        winreg.SetValueEx(k, "a", 0, winreg.REG_SZ, "owner")
    env = {**os.environ, "SC_TEST_BACKUPS": str(unseen.BACKUPS)}
    for step in ("task", "new"):
        subprocess.run([sys.executable, "-I", __file__, "unit", step], env=env)
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key) as k:
        got = sorted(winreg.EnumValue(k, i) for i in range(winreg.QueryInfoKey(k)[1]))
    winreg.DeleteKey(winreg.HKEY_CURRENT_USER, key)
    ok = got == [("a", "owner", winreg.REG_SZ)] and not list(unseen.BACKUPS.rglob("*.pkl"))
    print("PASS" if ok else f"FAIL: key after the new run {got}")
    return 0 if ok else 1


def main(app):
    if app == "unit":
        return unit()
    if not os.environ.get("SC_SCREEN_TURN"):
        return print("skipped: run in a screen turn (checks/agents.py --turn)")
    sys.path.insert(0, str(HERE))
    import unseen
    if unseen.running(EXE[app]):
        return print(f"skipped: {EXE[app]} is already running (not ours)")
    unseen.leftovers()  # a crash backup is the owner's copy: it goes back before this test copies anything
    if list(unseen.BACKUPS.glob("*/*.unseen.pkl")):
        return print("skipped: a backup from a run that did not finish is not put back yet")
    saved, pid = state(app), None
    try:
        p = subprocess.Popen([sys.executable, "-I", __file__, app, "task"], stdout=subprocess.PIPE, text=True)
        line = p.stdout.readline().split()
        assert line[:1] == ["done"], f"the task did not run: {line}"
        pid = int(line[1])
        unseen.kill(p.pid)  # the power cut
        p.wait()
        subprocess.run([sys.executable, "-I", __file__, app, "new"], check=True)
        left = unseen.running(EXE[app], pid)
        # Our app left open would save its changed setting when the owner closes it: close it as they would.
        if left:  # only while that number is still our app: once it ended, the number may be somebody else's
            subprocess.run(["taskkill", "/PID", str(pid)], capture_output=True)
        time.sleep(3)
        same = state(app) == saved
    finally:
        # Only the app this test started is closed. `saved` was taken after any crash backup went back, so it is
        # never older than that; a backup still on disk is put back by the next run instead.
        if pid and unseen.running(EXE[app], pid):
            unseen.kill(pid)
        time.sleep(2)
        if state(app) != saved and not list(unseen.BACKUPS.glob("*/*.unseen.pkl")):
            put(app, saved)
    ok = same and not left
    print("PASS" if ok else f"FAIL: settings put back {same}, our window closed {not left}")
    return 0 if ok else 1


if __name__ == "__main__":
    a = sys.argv[1:]
    sys.exit(unit(a[1]) if a[0] == "unit" and a[1:] else child(*a) if a[1:] else main(a[0]))
