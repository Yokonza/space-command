"""r34a: the installer's safe-install macros, tried in a test program of their own (never the real installer).
Run: python -I checks/installer_safe.py (or two at the same time: ... 0 and ... 1)   Everything lives under Temp and HKCU\\Software\\sc-nsis-test-<pid>, removed after."""
import ctypes, os, pathlib, shutil, subprocess, sys, tempfile, winreg

PID = os.getpid()
KEY = rf"Software\sc-nsis-test-{PID}"
HERE = pathlib.Path(__file__).resolve().parent
MAKENSIS = pathlib.Path(os.environ["LOCALAPPDATA"]) / "tauri" / "NSIS-3.13" / "makensis.exe"
ROOT = pathlib.Path(tempfile.gettempdir()) / f"sc-nsis-test-{PID}"
FILES = ["main.bin", "a.dll", "b.dll", "c.dll"]
fails = []


def build(ver):
    pay = ROOT / f"payload{ver}"
    pay.mkdir(parents=True)
    for f in FILES:
        (pay / f).write_bytes(f"version {ver} {f}\n".encode() + os.urandom(400 * 1024))
    out = ROOT / f"setup{ver}.exe"
    defs = [f"/DPID={PID}", f"/DSC_TEST={ROOT}", f"/DPAYLOAD={pay}", f"/DOUT={out}", f"/DVERSION={ver}.0.0"]
    r = subprocess.run([str(MAKENSIS), "/V2", "/INPUTCHARSET", "UTF8", *defs, str(HERE / "installer_safe.nsi")], capture_output=True, text=True)
    if r.returncode:
        sys.exit("makensis failed:\n" + (r.stdout + r.stderr)[-3000:])
    return out


def run(exe, d, *opts):
    # NSIS takes /D= last and unquoted, spaces and all.
    r = subprocess.run(" ".join([f'"{exe}"', *opts, f"/D={d}"]), capture_output=True, timeout=120)
    return r.returncode, r.stdout.decode("mbcs", "replace")


def reg(sub, name):
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, rf"{KEY}\{sub}") as k:
            return winreg.QueryValueEx(k, name)[0]
    except OSError:
        return None


def version(d):
    p = d / "sc-nsis-test.exe"
    return p.read_bytes()[:10].decode()[-2:].strip() if p.exists() else None


def check(name, ok, why=""):
    print(("ok   " if ok else "FAIL ") + name + (f": {why}" if not ok else ""))
    if not ok:
        fails.append(name)


def clean_install(d, ver):
    """Installed whole, as `ver`, with nothing left aside."""
    return (version(d) == str(ver) and all((d / f).exists() for f in ["a.dll", "b.dll", "c.dll"]) and reg("Uninstall", "DisplayVersion") == f"{ver}.0.0"
            and not (d / ".sc-new").exists() and not pathlib.Path(f"{d}.sc-old").exists() and not pathlib.Path(f"{d}.sc-done").exists())


def nothing_left(d):
    """A new install that did not finish left nothing: no folder, Apps entry, shortcut or start entry."""
    return (not d.exists() and reg("Uninstall", "DisplayVersion") is None and reg("Run", "SC NSIS Test") is None
            and not (ROOT / "start" / "SC NSIS Test.lnk").exists() and not (ROOT / "desk" / "SC NSIS Test.lnk").exists())


def reset(d):
    for p in [d, pathlib.Path(f"{d}.sc-old"), pathlib.Path(f"{d}.sc-done")]:
        shutil.rmtree(p, ignore_errors=True)
    for lnk in [ROOT / "start" / "SC NSIS Test.lnk", ROOT / "desk" / "SC NSIS Test.lnk"]:
        lnk.unlink(missing_ok=True)
    for sub in ["Uninstall", "Product", "Run"]:
        try:
            winreg.DeleteKey(winreg.HKEY_CURRENT_USER, rf"{KEY}\{sub}")
        except OSError:
            pass


def cases(v1, v2, d):
    tag = f" [{d.name}]"
    reset(d)
    code, _ = run(v1, d)
    check("new install" + tag, code == 0 and clean_install(d, 1) and reg("Run", "SC NSIS Test") is not None, f"exit {code}")
    code, _ = run(v2, d)
    check("over an old install" + tag, code == 0 and clean_install(d, 2), f"exit {code}")
    for what, opt in [("cancelled at half", "/CANCELAT=2"), ("cancelled after the Apps entry and shortcuts", "/CANCELAT=5"), ("disk full at half", "/LIMITKB=1000")]:
        reset(d)
        code, _ = run(v1, d, opt)
        check(f"new, {what}" + tag, code != 0 and nothing_left(d), f"exit {code}")
        reset(d)
        run(v1, d)
        code, _ = run(v2, d, opt)
        check(f"over an old one, {what}" + tag, code != 0 and clean_install(d, 1), f"exit {code}, version {version(d)}")
    reset(d)
    code, out = run(v1, d, "/FREEMB=150")
    check("new, drive too full: says it and changes nothing" + tag,
          code == 3 and "needs 202 MB free on drive" in out and "only 150 MB is free" in out and nothing_left(d), f"exit {code} {out!r}")
    run(v1, d)
    code, out = run(v2, d, "/FREEMB=150")
    check("over an old one, drive too full (room for both)" + tag, code == 3 and "needs 204 MB" in out and clean_install(d, 1), f"exit {code} {out!r}")
    with open(d / "a.dll", "rb"):
        code, out = run(v2, d)
    check("over an old one, a file in use: nothing changed" + tag, code == 4 and "is in use" in out and clean_install(d, 1), f"exit {code} {out!r}")
    reset(d)
    code, _ = run(v1, d, "/CRASHAT=2")
    half = d.exists() and (d / ".sc-new").exists()
    code2, _ = run(v1, d)
    check("new, power cut at half, the next run repairs it" + tag, code == 9 and half and code2 == 0 and clean_install(d, 1), f"exit {code}/{code2}")
    code, _ = run(v2, d, "/CRASHAT=2")
    aside = pathlib.Path(f"{d}.sc-old").exists()
    code2, _ = run(v2, d, "/FREEMB=1")
    check("over an old one, power cut at half: the next run brings the old one back" + tag,
          code == 9 and aside and code2 == 3 and clean_install(d, 1), f"exit {code}/{code2}")
    code, _ = run(v2, d)
    check("then the new one installs" + tag, code == 0 and clean_install(d, 2), f"exit {code}")


def theirs(v1, v2, d):
    """The person's own files: in a folder they picked, and put into our folder. Never renamed away, never deleted."""
    def put(at):
        (at / "photos").mkdir(parents=True)
        (at / "photos" / "cat.jpg").write_bytes(b"cat")
        (at / "notes.txt").write_text("mine")

    def kept(at):
        return (at / "photos" / "cat.jpg").exists() and (at / "notes.txt").exists() and (at / "notes.txt").read_text() == "mine"

    tag, sub = f" [{d.name}]", d / "SC NSIS Test"
    for what, opt in [("", ""), (", cancelled at half", "/CANCELAT=2")]:
        reset(d)
        put(d)
        code, _ = run(v1, d, opt)
        check(f"a folder with other files in it{what}: they stay, ours is a folder inside" + tag,
              kept(d) and ((code == 0 and clean_install(sub, 1)) if not opt else (code != 0 and nothing_left(sub))), f"exit {code}, {kept(d)}")
    reset(d)
    put(sub)
    (d / "x.txt").write_text("x")
    code, out = run(v1, d)
    check("other files there too: says it and changes nothing" + tag, code == 5 and "other files" in out and kept(sub) and (d / "x.txt").exists(), f"exit {code} {out!r}")
    for what, opt, ver in [("", "", 2), (", cancelled after the Apps entry", "/CANCELAT=5", 1), (", drive too full", "/FREEMB=1", 1)]:
        reset(d)
        run(v1, d)
        put(d)
        code, _ = run(v2, d, opt)
        check(f"their files inside our folder stay over an update{what}" + tag, kept(d) and clean_install(d, ver), f"exit {code}, {kept(d)}")
    # The PC went off after the new version was whole, before the old folder was gone.
    reset(d)
    run(v2, d)
    put(pathlib.Path(f"{d}.sc-done"))
    pathlib.Path(f"{d}.sc-done", ".sc-version").write_text("2.0.0")
    code, _ = run(v2, d)
    check("power cut while the old version was removed: their files come along" + tag, code == 0 and kept(d) and clean_install(d, 2), f"exit {code}, {kept(d)}")
    # Folders the person named "<folder>.sc-old" / ".sc-done" are theirs: never put back over, moved or deleted (r35g).
    for end in [".sc-old", ".sc-done"]:
        reset(d)
        mine = pathlib.Path(f"{d}{end}")
        put(d)
        put(mine)
        code, _ = run(v1, d)
        check(f"a folder of theirs named {end} is left alone" + tag, kept(d) and kept(mine) and clean_install(sub, 1), f"exit {code}")
        shutil.rmtree(mine, ignore_errors=True)
    # An uninstall leaves the saved folder in the registry: that folder with their files is not taken for ours (r35g).
    reset(d)
    put(d)
    with winreg.CreateKey(winreg.HKEY_CURRENT_USER, rf"{KEY}\Product") as k:
        winreg.SetValueEx(k, "", 0, winreg.REG_SZ, str(d))
    code, _ = run(v1, d)
    check("a stale install folder key: their folder gets ours inside" + tag, code == 0 and kept(d) and clean_install(sub, 1), f"exit {code}")
    # r35j: an update cut off, then they put files into the half new folder: the next run keeps them.
    reset(d)
    run(v1, d)
    code, _ = run(v2, d, "/CRASHAT=2")
    put(d)
    code2, _ = run(v2, d)
    check("an update cut off, then their files in the half new folder: kept" + tag, code == 9 and code2 == 0 and kept(d) and clean_install(d, 2), f"exit {code}/{code2}")
    # A new install cut off, then their files in it: a run that fails leaves them, the next one installs over them.
    reset(d)
    code, _ = run(v1, d, "/CRASHAT=2")
    put(d)
    code2, _ = run(v1, d, "/CANCELAT=2")
    after_fail = kept(d)
    code3, _ = run(v1, d)
    check("a new install cut off, then their files in it: never deleted" + tag,
          code == 9 and code2 != 0 and after_fail and code3 == 0 and kept(d) and clean_install(d, 1), f"exit {code}/{code2}/{code3}, {after_fail}")
    # A virus scanner took our program: the saved folder with our uninstaller is still ours, no folder inside it.
    reset(d)
    run(v1, d)
    (d / "uninstall.exe").write_bytes(b"u")
    (d / "sc-nsis-test.exe").unlink(missing_ok=True)
    code, _ = run(v2, d)
    check("our program gone, our uninstaller there: the update goes into the same folder" + tag, code == 0 and clean_install(d, 2) and not sub.exists(), f"exit {code}")
    # A drive root (faked with /ROOT=) always gets a folder of ours, also after a cut off install with their files beside it.
    reset(d)
    d.mkdir(parents=True)
    code, _ = run(v1, d, f'/ROOT="{d}"')
    check("an empty drive root gets a folder of ours" + tag, code == 0 and clean_install(sub, 1) and not (d / "sc-nsis-test.exe").exists(), f"exit {code}")
    reset(d)
    d.mkdir(parents=True)
    code, _ = run(v1, d, f'/ROOT="{d}"', "/CRASHAT=2")
    put(d)
    code2, _ = run(v1, d, f'/ROOT="{d}"')
    check("a drive root cut off, then their files on it: kept" + tag, code == 9 and code2 == 0 and kept(d) and clean_install(sub, 1), f"exit {code}/{code2}")
    # A second installer at the same time: says it and changes nothing.
    reset(d)
    h = ctypes.windll.kernel32.CreateMutexW(None, False, f"SpaceCommandSetup-{PID}")
    try:
        code, out = run(v1, d)
    finally:
        ctypes.windll.kernel32.CloseHandle(h)
    check("a second installer at the same time: says it, changes nothing" + tag,
          code == 6 and "already running" in out and not (d / "sc-nsis-test.exe").exists(), f"exit {code} {out!r}")
    reset(d)


def asks_nothing(exe, d):
    f = ROOT / "welcome.txt"
    run(exe, d, f"/WELCOME={f}")
    return f.exists() and f.read_text().split("|")[0] == "1"


def main():
    if not MAKENSIS.exists():
        sys.exit(f"makensis is not at {MAKENSIS}")
    ROOT.mkdir()
    try:
        v1, v2 = build(1), build(2)
        both = [ROOT / "plain", ROOT / "with space ü বা" / "Space Command"]
        for d in both if len(sys.argv) < 2 else [both[int(sys.argv[1])]]:
            d.parent.mkdir(parents=True, exist_ok=True)
            cases(v1, v2, d)
            theirs(v1, v2, d)
        d = ROOT / "plain"
        reset(d)
        run(v1, d)
        check("an upgrade in the window asks nothing after Welcome", asks_nothing(v2, d))
        check("the same version keeps Tauri's own question", not asks_nothing(v1, d))
        run(v2, d)
        check("a downgrade keeps Tauri's own question", not asks_nothing(v1, d))
    finally:
        reset(ROOT / "plain")
        shutil.rmtree(ROOT, ignore_errors=True)
        try:
            winreg.DeleteKey(winreg.HKEY_CURRENT_USER, KEY)
        except OSError:
            pass
    print(f"{'all passed' if not fails else str(len(fails)) + ' failed'}")
    sys.exit(1 if fails else 0)


main()
