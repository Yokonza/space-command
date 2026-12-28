"""Review 12 #6: the installed rehearsal puts back the person's own Space Command startup entry, also after a crash.
python checks/test_installed_run.py (psutil is in the user site)   Fakes only: a temp folder and HKCU\\Software\\SpaceCommandTest."""
import subprocess, sys, tempfile, winreg
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import installed  # noqa: E402

KEY = r"Software\SpaceCommandTest\Run"
OWN = r'"D:\portable\space-command.exe" --tray'


def entry():
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, KEY) as k:
            return winreg.QueryValueEx(k, "Space Command")
    except FileNotFoundError:
        return None


def put(v):
    with winreg.CreateKey(winreg.HKEY_CURRENT_USER, KEY) as k:
        winreg.SetValueEx(k, "Space Command", 0, winreg.REG_EXPAND_SZ, v)


def main():
    bad, disk = 0, Path(tempfile.mkdtemp()) / "run-entry.json"
    for name, crash in (("given back after the rehearsal", False), ("given back after a crash", True)):
        put(OWN)
        installed.keep_run(disk, KEY)
        ok = entry() is None and disk.exists()  # out of the way while the rehearsal runs
        put(r'"C:\installed\space-command.exe" --tray')  # the rehearsal turns Start with Windows on
        if crash:
            installed.keep_run(disk, KEY)  # next run: the old copy goes back first, and is not replaced
            ok &= entry() is None
        installed.give_back_run(disk, KEY)
        ok &= entry() == (OWN, winreg.REG_EXPAND_SZ) and not disk.exists()
        print("PASS" if ok else "FAIL", name, entry())
        bad += not ok
    subprocess.run(["reg", "delete", "HKCU\\" + KEY, "/f"], capture_output=True)
    installed.keep_run(disk, KEY)  # none before: none after
    put("rehearsal")
    installed.give_back_run(disk, KEY)
    print("PASS" if entry() is None else "FAIL", "no entry before, none after")
    bad += entry() is not None
    subprocess.run(["reg", "delete", "HKCU\\" + KEY, "/f"], capture_output=True)
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
