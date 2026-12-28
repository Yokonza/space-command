"""Unseen board backups, with fakes only: temp folders, a test key under HKCU\\Software\\SpaceCommandTest, a fake
process list and killer. No window, no real app, no real setting. python -I checks/test_unseen_fakes.py"""
import ctypes, pickle, subprocess, sys, tempfile, traceback, types, winreg
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import unseen  # noqa: E402

ROOT = r"Software\SpaceCommandTest\unseen-fakes"
HK = winreg.HKEY_CURRENT_USER
REAL = unseen.subprocess
RUNNING = set()  # (exe, pid) the fake process list shows
KILLED = []
LAUNCHED = []


def fake_running(exe, pid=None):
    return (exe, pid) in RUNNING if pid else any(e == exe for e, _ in RUNNING)


def fake_kill(pid):
    KILLED.append(pid)
    RUNNING.difference_update({p for p in RUNNING if p[1] == pid})


def setval(key, name, v):
    with winreg.CreateKey(HK, key) as k:
        winreg.SetValueEx(k, name, 0, winreg.REG_SZ, v)


def getval(key, name):
    with winreg.OpenKey(HK, key) as k:
        return winreg.QueryValueEx(k, name)[0]


def fresh():
    subprocess.run(["reg", "delete", "HKCU\\" + ROOT, "/f"], capture_output=True)
    RUNNING.clear(), KILLED.clear(), LAUNCHED.clear()
    unseen.BACKUPS = Path(tempfile.mkdtemp())
    unseen.running = fake_running
    unseen.kill = fake_kill
    unseen.until = lambda f, s: f()
    unseen.tops = lambda: {}
    unseen.shown = lambda name: False
    unseen.time = types.SimpleNamespace(sleep=lambda s: None)
    unseen.subprocess = types.SimpleNamespace(run=REAL.run, Popen=lambda a: LAUNCHED.append(
        (a, sorted(p.name for p in unseen.BACKUPS.rglob("*.pkl")))))


def backups():
    return list(unseen.BACKUPS.rglob("*.pkl"))


def test_crash_backup_restored_first():
    key = ROOT + r"\charmap"
    setval(key, "a", "owner")
    unseen.Restore("Test", key=key)  # a run that then died
    setval(key, "a", "task")
    r = unseen.Restore("Test", key=key)  # the next run: the owner's copy goes back before anything else
    assert getval(key, "a") == "owner", "crash backup not put back first"
    setval(key, "a", "task again")
    assert r.close() and getval(key, "a") == "owner" and not backups()


def test_leftover_not_put_back_means_no_task():
    key = ROOT + r"\held"
    setval(key, "a", "owner")
    unseen.Restore("Held", key=key, exe="held.exe")
    setval(key, "a", "task")
    RUNNING.add(("held.exe", 1))  # someone's copy holds it: the old backup cannot go back
    try:
        unseen.Restore("Held", key=key, exe="held.exe")
        raise AssertionError("task allowed while the crash backup is still out")
    except unseen.NotBacked:
        pass
    assert len(backups()) == 1, "crash backup lost"


def test_running_app_is_not_run():
    for kind, exe in (("snip", "SnippingTool.exe"), ("clock", "Time.exe")):
        fresh()
        RUNNING.add((exe, 1))
        h, why = unseen.open_target(kind, None, None)
        assert h is None and not LAUNCHED, f"{kind} ran while {exe} was running without a backup"
        assert not backups()


def test_clock_and_snip_backed_up_on_disk():
    for kind in ("snip", "clock"):
        fresh()
        folder = Path(tempfile.mkdtemp())
        (folder / "settings.dat").write_bytes(b"owner")
        unseen.PREFS[kind] = (folder, *unseen.PREFS[kind][1:])
        h, why = unseen.open_target(kind, None, None)  # the fake window never shows
        assert LAUNCHED and LAUNCHED[0][1], f"{kind} launched with no backup on disk"
        assert h is None and (folder / "settings.dat").read_bytes() == b"owner" and not backups()


def setbin(key, name, v, t=winreg.REG_BINARY):
    with winreg.CreateKey(HK, key) as k:
        winreg.SetValueEx(k, name, 0, t, v)


def exists(key):
    try:
        winreg.OpenKey(HK, key).Close()
        return True
    except FileNotFoundError:
        return False


def mru(*idx):
    return b"".join(i.to_bytes(4, "little") for i in idx) + b"\xff" * 4


def test_explorer_undoes_only_our_folder():
    shell = ROOT + r"\Shell"
    unseen.SHELL = shell
    m, b = shell + r"\BagMRU", shell + r"\Bags"
    setbin(m, "NodeSlots", b"\x02"), setbin(m, "MRUListEx", mru(0)), setbin(m, "0", "Owner".encode("utf-16-le"))
    setbin(m + r"\0", "NodeSlot", 1, winreg.REG_DWORD), setval(b + r"\1\Shell", "Mode", "owner")
    tmp = Path(tempfile.mkdtemp(prefix="sc-board-"))

    def original(kind, t, exe):
        assert backups(), "Explorer opened with no backup on disk"
        setval(b + r"\1\Shell", "Mode", "owner changed it meanwhile")
        setbin(m, "1", "Other".encode("utf-16-le")), setbin(m + r"\1", "NodeSlot", 2, winreg.REG_DWORD)
        setval(b + r"\2\Shell", "Mode", "owner's new folder")
        setbin(m, "2", b"\x10\x00" + t.name.upper().encode("utf-16-le"))
        setbin(m + r"\2", "NodeSlot", 3, winreg.REG_DWORD)
        setbin(m + r"\2\0", "NodeSlot", 4, winreg.REG_DWORD)  # sc-files under our temp folder
        setval(b + r"\3\Shell", "Mode", "tiles"), setval(b + r"\4\Shell", "Mode", "tiles")
        setbin(m, "NodeSlots", b"\x02" * 4), setbin(m, "MRUListEx", mru(2, 1, 0))
        return 7, []

    unseen.ORIGINAL = original
    h, closers = unseen.open_target("explorer", tmp, None)
    assert h == 7
    assert all(c.close() for c in closers)
    assert getval(b + r"\1\Shell", "Mode") == "owner changed it meanwhile", "owner's change undone"
    assert exists(b + r"\2") and exists(m + r"\1") and getval(m, "1"), "owner's new folder erased"
    assert not exists(b + r"\3") and not exists(b + r"\4") and not exists(m + r"\2"), "our bag left behind"
    with winreg.OpenKey(HK, m) as k:
        assert winreg.QueryValueEx(k, "MRUListEx")[0] == mru(1, 0)
        assert winreg.QueryValueEx(k, "NodeSlots")[0] == b"\x02\x02"
        try:
            winreg.QueryValueEx(k, "2")
            raise AssertionError("our item value left behind")
        except FileNotFoundError:
            pass
    assert not backups()


def test_registry_read_error_means_no_task():
    unseen.SHELL = ROOT + r"\Shell"
    setval(unseen.SHELL + r"\Bags\1", "Mode", "owner")
    real = unseen.winreg

    def boom(k, i):
        raise PermissionError(5, "Access is denied")

    unseen.winreg = types.SimpleNamespace(**{n: getattr(real, n) for n in dir(real) if not n.startswith("__")})
    unseen.winreg.EnumValue = boom
    unseen.ORIGINAL = lambda *a: (_ for _ in ()).throw(AssertionError("Explorer opened with no backup"))
    try:
        h, why = unseen.open_target("explorer", Path(tempfile.mkdtemp()), None)
    finally:
        unseen.winreg = real
    assert h is None and "not run" in why and not backups(), why


def test_old_flat_backup_restored():
    key = ROOT + r"\old"
    setval(key, "a", "task"), setval(key + r"\sub", "s", "owner")
    d = unseen.BACKUPS / "Old" / "old.unseen.pkl"
    d.parent.mkdir(parents=True)
    d.write_bytes(pickle.dumps({"disk": d, "key": key, "file": None, "exe": None, "pid": None, "bytes": None,
                                "values": [("a", "owner", winreg.REG_SZ)]}))  # 0c698e7: a flat value list
    unseen.leftovers()
    assert getval(key, "a") == "owner" and getval(key + r"\sub", "s") == "owner" and not backups()


def hive(seq1, seq2, body=b"owner"):
    return b"regf" + seq1.to_bytes(4, "little") + seq2.to_bytes(4, "little") + body


def lock(path):
    """Holds the file open with no sharing, as a running app or its broker does."""
    k = ctypes.windll.kernel32
    k.CreateFileW.restype = ctypes.c_void_p
    h = k.CreateFileW(str(path), 0x80000000, 0, None, 3, 0, None)
    assert h and h != ctypes.c_void_p(-1).value, "could not lock the test file"
    return lambda: k.CloseHandle(ctypes.c_void_p(h))


def test_no_hive_logs_backed_up():
    for kind in ("snip", "clock"):
        assert not [n for n in unseen.PREFS[kind][1] if ".LOG" in n], f"{kind} backs up hive logs"


def test_locked_file_keeps_backup_and_retries_next_start():
    f = Path(tempfile.mkdtemp()) / "settings.dat"
    f.write_bytes(hive(5, 5))
    r = unseen.Restore("Locked", file=f, exe="app.exe")
    f.write_bytes(hive(9, 8, b"task"))
    free = lock(f)
    try:
        ok = r.close()  # must not raise: the board goes on with other apps
    finally:
        free()
    assert not ok and len(backups()) == 1, "backup dropped although the file could not be written"
    unseen.leftovers()  # next start, the file is free again
    assert f.read_bytes() == hive(5, 5) and not backups()


def test_hive_sequence_numbers_checked():
    f = Path(tempfile.mkdtemp()) / "settings.dat"
    f.write_bytes(hive(7, 6))  # copied mid-write: needs the logs, which are never copied
    try:
        unseen.Restore("Dirty", file=f)
        raise AssertionError("a hive with unequal sequence numbers was taken as the owner's copy")
    except unseen.NotBacked:
        pass
    assert not backups()


def test_clock_resets_every_timer_the_task_started():
    """A timer the task started on any card is reset; one already running at the start (the owner's) is not.
    A started timer left running rings after Clock closes and its notification holds the front (19 Dec)."""
    running, pressed, calls = {"3 min"}, [], []  # the owner's 3 min timer already runs

    def read(nav=False):
        calls.append(nav)
        return sorted(running)

    def press(labels):
        pressed.extend(labels)
        running.difference_update(labels)

    r = unseen.ResetTimer(7, read=read, press=press)
    assert calls == [False], "the page must not change before the task"
    running.update({"1 min", "10 min"})  # the AI started two timers
    assert r.close() and sorted(pressed) == ["1 min", "10 min"], pressed
    assert calls[-1] is True, "the check after the reset must find the Timer page"
    running.add("5 min")
    r2 = unseen.ResetTimer(7, read=read, press=lambda labels: None)  # a reset that does not take
    running.add("1 min")
    assert not r2.close(), "a timer still running after the reset must be reported"


def test_kills_only_our_pid():
    key = ROOT + r"\pid"
    setval(key, "a", "owner")
    r = unseen.Restore("Pid", key=key, exe="app.exe")
    r.own(42)
    RUNNING.add(("app.exe", 42))
    RUNNING.add(("app.exe", 99))  # someone else's copy
    assert not r.close(), "put back while another copy still holds it"
    assert KILLED == [42] and len(backups()) == 1


def test_hidden_system_file_put_back():
    f = Path(tempfile.mkdtemp()) / "settings.dat.LOG1"  # Snipping Tool's hive logs are hidden + system
    f.write_bytes(b"owner")
    subprocess.run(["attrib", "+h", "+s", str(f)], check=True)
    r = unseen.Restore("Snip", file=f)
    assert r.close() and not backups(), "a hidden system file was not put back"
    assert f.stat().st_file_attributes & 6 == 6, "its hidden and system marks were not kept"


def test_backup_test_kills_by_pid_only():
    src = (Path(__file__).parent / "test_unseen_backup.py").read_text(encoding="utf-8")
    assert "/IM" not in src, "test_unseen_backup.py kills by executable name"


if __name__ == "__main__":
    bad = 0
    for name, f in list(globals().items()):
        if name.startswith("test_"):
            fresh()
            try:
                f()
                print("PASS", name)
            except Exception:
                bad += 1
                print("FAIL", name, traceback.format_exc().strip().splitlines()[-1])
    fresh()
    sys.exit(1 if bad else 0)
