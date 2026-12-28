"""r39e: 0.0.1 installed, then 0.0.2 clicked through as a person would, with Tauri's own setup pages and our hooks.
Own name, own folder under Temp, own registry keys; the real Space Command is never touched. All removed after.
Run in a screen turn: python -I checks/agents.py --turn python -I checks/installer_update.py <installer.nsi> [hooks folder]
<installer.nsi> is the one `tauri build` left in <target>/x86_64-pc-windows-gnullvm/release/nsis/x64."""
import ctypes, os, pathlib, re, shutil, subprocess, sys, tempfile, time, winreg
from ctypes import wintypes as W

if os.environ.get("SC_SCREEN_TURN") != "1":
    sys.exit("skipped: it opens a window, so it runs only in a screen turn")
REPO = pathlib.Path(__file__).resolve().parent.parent
NSI = pathlib.Path(sys.argv[1])
HOOKS = pathlib.Path(sys.argv[2]) if len(sys.argv) > 2 else REPO / "app/installer"
FIRST = "93764b7"  # the commit of the first build the owner got
LOCAL = pathlib.Path(os.environ["LOCALAPPDATA"])
# A build started inside a packaged app (Claude) has its AppData kept apart under Packages: outside it the tool is only there.
MAKENSIS = next((p for p in (LOCAL / "tauri/NSIS-3.13/makensis.exe", *LOCAL.glob("Packages/Claude_*/LocalCache/Local/tauri/NSIS-3.13/makensis.exe")) if p.exists()), LOCAL / "tauri/NSIS-3.13/makensis.exe")
NAME = f"SC NSIS Test {os.getpid()}"
ROOT = pathlib.Path(tempfile.gettempdir()) / f"sc-nsis-update-{os.getpid()}"
DIR = ROOT / "installed here"
UNINST = rf"Software\Microsoft\Windows\CurrentVersion\Uninstall\{NAME}"
PRODUCT = rf"Software\SC NSIS Test\{NAME}"
RUN = r"Software\Microsoft\Windows\CurrentVersion\Run"
u = ctypes.WinDLL("user32")
u.SendMessageW.argtypes = u.PostMessageW.argtypes = [W.HWND, W.UINT, W.WPARAM, W.LPARAM]
u.GetDlgItem.restype, u.GetDlgItem.argtypes = W.HWND, [W.HWND, ctypes.c_int]
EACH = ctypes.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)
fails = []


def check(name, ok, why=""):
    print(("ok   " if ok else "FAIL ") + name + (f": {why}" if not ok else ""), flush=True)
    ok or fails.append(name)


def build(ver, hooks):
    at = ROOT / f"nsi{ver}"
    shutil.copytree(NSI.parent, at)
    pay = ROOT / f"payload{ver}" / "sc-nsis-test.exe"
    pay.parent.mkdir()
    pay.write_bytes(f"version {ver}".encode())
    t = (at / "installer.nsi").read_text("utf-8-sig")
    for key, val in {"PRODUCTNAME": NAME, "MANUFACTURER": "SC NSIS Test", "BUNDLEID": f"test.{ROOT.name}", "MAINBINARYNAME": "sc-nsis-test", "STARTMENUFOLDER": NAME,
                     "MAINBINARYSRCPATH": str(pay), "VERSION": ver, "VERSIONWITHBUILD": f"{ver}.0", "OUTFILE": str(ROOT / f"setup{ver}.exe")}.items():
        t, n = re.subn(rf'(?m)^!define {key} ".*"', lambda _: f'!define {key} "{val}"', t)
        n == 1 or sys.exit(f"{key} is not in {NSI}")
    t = re.sub(r'(?m)^!include ".*hooks\.nsh"', lambda _: f'!include "{hooks / "hooks.nsh"}"', t)
    t = re.sub(r'(?m)(File /a "/oname=[^"]+") ".*"', lambda m: f'{m[1]} "{pay}"', t)
    t = t.replace(str(LOCAL / "tauri"), str(MAKENSIS.parents[1]))
    (at / "installer.nsi").write_text(t, "utf-8-sig")
    r = subprocess.run([str(MAKENSIS), "/V2", "/INPUTCHARSET", "UTF8", "installer.nsi"], cwd=at, capture_output=True, text=True)
    r.returncode and sys.exit("makensis failed:\n" + (r.stdout + r.stderr)[-3000:])
    return ROOT / f"setup{ver}.exe"


def reg(key, name):
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key) as k:
            return winreg.QueryValueEx(k, name)[0]
    except OSError:
        return None


def controls(pid):
    """(window, [(handle, class, text)]) of the setup window of `pid`: only what is visible."""
    tops, out = [], []
    owner = W.DWORD()

    def top(h, _):
        u.GetWindowThreadProcessId(h, ctypes.byref(owner))
        if owner.value == pid and u.IsWindowVisible(h):
            tops.append(h)
        return True

    def child(h, _):
        c, t = ctypes.create_unicode_buffer(64), ctypes.create_unicode_buffer(400)
        u.GetClassNameW(h, c, 64), u.SendMessageW(h, 13, 400, ctypes.cast(t, ctypes.c_void_p).value)
        if u.IsWindowVisible(h) and t.value.strip():
            out.append((h, c.value, t.value.strip()))
        return True

    u.EnumWindows(EACH(top), 0)
    for h in tops[:1]:
        u.EnumChildWindows(h, EACH(child), 0)
    return (tops[0] if tops else None), out


def click_through(exe):
    """Presses the setup's main button on every page, as a person who only agrees. Gives back each page's words."""
    p, pages, end = subprocess.Popen([str(exe)]), [], time.time() + 40
    while p.poll() is None and time.time() < end:
        time.sleep(0.4)
        top, cs = controls(p.pid)
        words = " | ".join(t for _, _, t in cs)
        nxt = top and u.GetDlgItem(top, 1)
        if not nxt or not u.IsWindowEnabled(nxt) or (pages and pages[-1] == words):
            continue
        pages.append(words)
        for h, _, t in cs:
            if t.lstrip("&").startswith("Run "):
                u.SendMessageW(h, 0xF1, 0, 0)  # our stand-in for the program cannot run
        u.PostMessageW(nxt, 0xF5, 0, 0)
    if p.poll() is None:
        p.kill()
        pages.append("(did not end by itself)")
    return pages


def main():
    ROOT.mkdir()
    old = ROOT / "old-hooks"
    old.mkdir()
    try:
        for f in subprocess.run(["git", "ls-tree", "--name-only", f"{FIRST}:app/installer"], cwd=REPO, capture_output=True, text=True, check=True).stdout.split():
            (old / f).write_bytes(subprocess.run(["git", "show", f"{FIRST}:app/installer/{f}"], cwd=REPO, capture_output=True, check=True).stdout)
        one, two = build("0.0.1", old), build("0.0.2", HOOKS)
        subprocess.run(f'"{one}" /S /D={DIR}', timeout=60)
        check("0.0.1 is installed", reg(UNINST, "DisplayVersion") == "0.0.1" and (DIR / "sc-nsis-test.exe").read_bytes() == b"version 0.0.1")
        # The old uninstaller would take the start entry away: that it stays shows the uninstaller never ran.
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, RUN, 0, winreg.KEY_SET_VALUE) as k:
            winreg.SetValueEx(k, NAME, 0, winreg.REG_SZ, "x")
        pages = click_through(two)
        for p in pages:
            print("     page:", p[:230])
        check("0.0.2 went into the same folder by itself", reg(UNINST, "DisplayVersion") == "0.0.2" and (DIR / "sc-nsis-test.exe").exists() and (DIR / "sc-nsis-test.exe").read_bytes() == b"version 0.0.2")
        check("nothing was uninstalled first", reg(RUN, NAME) == "x")
        check("two pages only: Welcome and Finish", len(pages) == 2, f"{len(pages)} pages")
        check("nothing left aside", [x.name for x in ROOT.glob("installed here*")] == ["installed here"])
    finally:
        if (DIR / "uninstall.exe").exists():
            subprocess.run(f'"{DIR / "uninstall.exe"}" /S _?={DIR}', timeout=60)
        for key in [UNINST, PRODUCT, r"Software\SC NSIS Test"]:
            try:
                winreg.DeleteKey(winreg.HKEY_CURRENT_USER, key)
            except OSError:
                pass
        try:
            with winreg.OpenKey(winreg.HKEY_CURRENT_USER, RUN, 0, winreg.KEY_SET_VALUE) as k:
                winreg.DeleteValue(k, NAME)
        except OSError:
            pass
        shutil.rmtree(ROOT, ignore_errors=True)
    print("all passed" if not fails else f"{len(fails)} failed")
    sys.exit(1 if fails else 0)


if __name__ == "__main__":
    main()
