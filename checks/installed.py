"""Installs the setup .exe, uses the INSTALLED app like a person would, then uninstalls it.
python checks/installed.py "<...>/Space Command_<version>_x64-setup.exe" [install dir]
--may <install dir>: only says whether it would refuse (exit 1).
With an install dir: installer checks only (version, tray, single instance, Start with Windows, quit, uninstall), no UI tasks.
UI is driven through WebView2's debug port by checks/installed_ui.mjs (page-only input, no Windows keys).
Real tasks act only on our own testwin "SC Bench", with a full-screen window of ours behind it."""
import ctypes, json, os, re, subprocess, sys, tempfile, time, urllib.request, winreg
from ctypes import wintypes as W
from pathlib import Path

import psutil

sys.path.insert(0, str(Path(__file__).parent))
from agents import TASKS, children, wait_turn  # noqa: E402
from theirs import shut_out  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
ISOLATE = {}  # data env vars, set when data folders from other runs already exist
PORT = 9381
LA = Path(os.environ["LOCALAPPDATA"])
INSTALL, DATA, WEBDATA = Path(sys.argv[2]) if len(sys.argv) > 2 else LA / "Space Command", LA / "SpaceCommand", LA / "app.spacecommand"
UNINST = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Space Command"
PROGRAMS = Path(os.environ["APPDATA"]) / "Microsoft/Windows/Start Menu/Programs"
TESTWIN = ROOT / "target/x86_64-pc-windows-gnullvm/release/testwin.exe"
u = ctypes.WinDLL("user32")
results = []


def check(name, ok, detail=""):
    results.append((name, bool(ok), str(detail)))
    print(f"{'PASS' if ok else 'FAIL'}  {name}  {detail}", flush=True)
    return ok


def ui(step, arg=None):
    p = subprocess.run(["node", ROOT / "checks/installed_ui.mjs", str(PORT), step, *([arg] if arg else [])], capture_output=True, text=True, encoding="utf-8", timeout=400)
    try:
        r = json.loads(p.stdout.strip().splitlines()[-1])
    except (IndexError, json.JSONDecodeError):
        r = {"fail": (p.stderr or p.stdout)[-300:]}
    if r.get("errors"):
        check(f"no page errors during {step} {arg or ''}".strip(), False, "; ".join(r["errors"])[:400])
    return r


def desktop():
    buf = ctypes.create_unicode_buffer(260)
    ctypes.windll.shell32.SHGetFolderPathW(None, 0x10, None, 0, buf)
    return Path(buf.value)


RUN = r"Software\Microsoft\Windows\CurrentVersion\Run"
SAVED_RUN = Path(r"D:\build\test-backups\Space Command\run-entry.json")  # CLAUDE.md "crash-safe backups"


def give_back_run(path=SAVED_RUN, key=RUN):
    """Puts back the person's own startup entry (a portable copy's, say) from the disk copy, also one a crashed run
    left, then drops the copy."""
    if not path.exists():
        return
    d = json.loads(path.read_text(encoding="utf-8"))
    with winreg.CreateKey(winreg.HKEY_CURRENT_USER, key) as k:
        if d:
            winreg.SetValueEx(k, "Space Command", 0, d[1], d[0])
        else:
            try:
                winreg.DeleteValue(k, "Space Command")
            except FileNotFoundError:
                pass
    path.unlink()


def keep_run(path=SAVED_RUN, key=RUN):
    """The person's startup entry goes to disk, then out of the way: the rehearsal starts as on a new PC."""
    give_back_run(path, key)
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key) as k:
            d = list(winreg.QueryValueEx(k, "Space Command"))
    except FileNotFoundError:
        d = None
    path.parent.mkdir(parents=True, exist_ok=True)
    path.with_suffix(".tmp").write_text(json.dumps(d), encoding="utf-8")
    os.replace(path.with_suffix(".tmp"), path)
    if d:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key, 0, winreg.KEY_SET_VALUE) as k:
            winreg.DeleteValue(k, "Space Command")


def run_key(key=RUN, name="Space Command"):
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key) as k:
            return winreg.QueryValueEx(k, name)[0]
    except OSError:
        return None


def tree(pid):
    try:
        p = psutil.Process(pid)
        return [p, *p.children(recursive=True)]
    except psutil.NoSuchProcess:
        return []


def front_pid():
    pid = W.DWORD()
    u.GetWindowThreadProcessId(u.GetForegroundWindow(), ctypes.byref(pid))
    return pid.value


def class_names(pid):
    out = []
    each = ctypes.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)

    def f(h, _):
        p = W.DWORD()
        u.GetWindowThreadProcessId(h, ctypes.byref(p))
        if p.value == pid:
            b = ctypes.create_unicode_buffer(64)
            u.GetClassNameW(h, b, 64)
            out.append(b.value)
        return True

    u.EnumWindows(each(f), 0)
    return out


def install(setup):
    t = time.time()
    subprocess.run([setup, "/S", *([f"/D={INSTALL}"] if len(sys.argv) > 2 else [])], check=True, timeout=180)
    check("silent install", (INSTALL / "space-command.exe").exists(), f"{time.time() - t:.1f} s to {INSTALL}")
    want = ["space-command.exe", "sc-hands.exe", "WebView2Loader.dll", "onnxruntime.dll", "sherpa-onnx-c-api.dll", "uninstall.exe"]
    missing = [f for f in want if not (INSTALL / f).exists()]
    size = sum(f.stat().st_size for f in INSTALL.rglob("*") if f.is_file()) / 2**20
    check("installed files", not missing, f"missing {missing}" if missing else f"{len(list(INSTALL.rglob('*')))} files, {size:.0f} MB")
    lnk = [str(p.relative_to(PROGRAMS)) for p in PROGRAMS.rglob("Space Command*.lnk")]
    check("Start menu shortcut", lnk, lnk)
    check("desktop shortcut", (desktop() / "Space Command.lnk").exists(), desktop())
    check("Start with Windows off after install", run_key() is None, run_key() or "no Run entry")


def start():
    env = {**os.environ, **ISOLATE, "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS": f"--remote-debugging-port={PORT}"}
    wait_turn()  # the running app holds the acting lock for its whole life, so wait once, here
    shut_out(Path(ISOLATE.get("SC_APP_DATA", DATA)) / "settings.json")
    app = subprocess.Popen([INSTALL / "space-command.exe"], env=env, cwd=INSTALL)
    t = time.time()
    while time.time() - t < 30:
        if app.poll() is not None:
            check("installed app starts", False, f"exited {app.returncode} (another copy running?)")
            return None
        try:
            urllib.request.urlopen(f"http://127.0.0.1:{PORT}/json/version", timeout=1)
            break
        except OSError:
            time.sleep(0.3)
    check("installed app starts", app.poll() is None, f"debug port up in {time.time() - t:.1f} s")
    while app.poll() is None and "tray_icon_app" not in class_names(app.pid) and time.time() - t < 30:
        time.sleep(0.05)
    check("start to tray icon", "tray_icon_app" in class_names(app.pid), f"{time.time() - t:.2f} s")
    return app


def installer_checks(app):
    want = re.search(r'^version = "(.+)"', (ROOT / "Cargo.toml").read_text(), re.M)[1]
    ps = f"(Get-Item -LiteralPath '{INSTALL / 'space-command.exe'}').VersionInfo.ProductVersion"
    exe = subprocess.run(["powershell", "-NoProfile", "-Command", ps], capture_output=True, text=True).stdout.strip()
    reg = run_key(UNINST, "DisplayVersion")
    check("version matches Cargo.toml (tauri.conf.json has none)", exe == reg == want, f"exe {exe}, Apps list {reg}, want {want}")
    t = time.time()
    two = subprocess.Popen([INSTALL / "space-command.exe"], env={**os.environ, **ISOLATE}, cwd=INSTALL)
    try:
        code = two.wait(15)
    except subprocess.TimeoutExpired:
        code = None
    mine = [p.pid for p in psutil.process_iter(["exe"]) if (p.info["exe"] or "").startswith(str(INSTALL)) and p.info["exe"].endswith("space-command.exe") and p.pid != app.pid]
    check("single instance: a second start ends and leaves no second process", code is not None and not mine and app.poll() is None, f"second exited {code} in {time.time() - t:.1f} s, others {mine}")
    r = ui("call", json.dumps(["set", {"path": "general.start_with_windows", "value": True}]))
    time.sleep(1)
    check("Start with Windows on writes the Run entry", run_key() == f'"{INSTALL / "space-command.exe"}" --tray', r.get("fail") or run_key())


def setup_and_pages():
    r = ui("setup")
    check("first-run setup walks through", r.get("seen") == ["setup shown", "setup finished"], r.get("fail") or r.get("seen"))
    check("setup offers the coding agents found on this PC", "Claude Code" in (r.get("offered") or []), f"offered {r.get('offered')}")
    check("setup: model picker lists haiku, sonnet, opus", {"haiku", "sonnet", "opus"} <= set(r.get("models") or []), r.get("models"))
    check("setup: Use as thinking AI picks Claude Code (haiku)", r.get("in_use_setup") == "In use: Claude Code (haiku)", r.get("in_use_setup"))
    check("brain is claude-code:haiku (picked in the UI)", r.get("brain") == "claude-code:haiku", r.get("brain"))
    check("Claude Code connects (Connections > Agents)", (r.get("conn") or {}).get("status") in ("ready", "installed"), r.get("conn"))
    check("Connections > Agents: Use as thinking AI, shown in use", "Use as thinking AI" in (r.get("claude_code_buttons") or []) and r.get("in_use_agents") == "In use: Claude Code (haiku)", f"buttons {r.get('claude_code_buttons')}, {r.get('in_use_agents')!r}")
    words = {"installed": "Installed, not tried yet", "ready": "Ready"}.get(r.get("status"))
    check("Home shows the chosen AI and its status", r.get("thinks") == "Claude Code (haiku)" and r.get("title") == words, f"Thinks {r.get('thinks')!r}, title {r.get('title')!r}, status {r.get('status')}")
    r = ui("pages")
    check("every page and settings section opens", not r.get("fail"), r.get("fail") or f"{len(r.get('visited', []))} views: " + ", ".join(r.get("visited", [])))
    lk = r.get("look", {})
    check("themes day/night/dusk", [lk.get(t) for t in ("Day", "Night", "Dusk")] == ["light", "dark", "purple"], lk)
    check("glass off and on", lk.get("glass_off") is False and lk.get("glass_on") is True, "")
    check("caption fonts and sizes", lk.get("font_Georgia") == "Georgia" and lk.get("size_16") == 16 and lk.get("size_40") == 40, "")
    check("Act mode set in Control and safety", r.get("mode") == "act", f"takeover (step back when I move) = {r.get('takeover')}")


def self_edits(app, net):
    ui("menu", "bg=glass")
    for text, key, want, undo in [
        ("Hide your text background", "background", "none", "glass"),
        ("stay as only a logo", "replies_shown", False, "show replies again"),
        ("do not send any texts as replies", "replies_shown", False, "show replies again"),
    ]:
        if "do not" in text and front_pid() not in {net.pid, *(p.pid for p in tree(app.pid))}:
            check(f'self-edit "{text}"', False, "skipped: this one goes to the AI, which may look at the screen, and a window that is not ours is in front")
            continue
        r = ui("ask", text)
        check(f'self-edit "{text}"', r.get(key) == want, f"{key}={r.get(key)} in {r.get('ms')} ms, said {r.get('replies')}" + (f" {r['fail']}" if r.get("fail") else ""))
        if r.get(key) != want:
            continue  # nothing changed, so nothing to undo
        back = ui("ask", undo)
        check(f'undo "{undo}"', not back.get("fail") and back.get(key) not in (want, None), f"{key}={back.get(key)}")


def tasks(app, net):
    if not TESTWIN.exists():
        check("testwin built", False, TESTWIN)
        return app
    # The person's way to type a task: click the logo, which opens the typing bar.
    r = ui("bar", "glass")
    time.sleep(1)
    bar = app.poll() is None and not r.get("fail")
    check("logo click opens the typing bar and it answers", bar, r.get("fail") or f"{r.get('ms')} ms" if app.poll() is None else f"app ended (exit {app.returncode}) on the logo click")
    if app.poll() is not None:
        app = start()  # same data folder: brain and Act mode are kept
        if not app:
            return app
    for text, good in [TASKS[1], TASKS[0], TASKS[2]]:
        with tempfile.TemporaryDirectory(prefix="sc-installed-", ignore_cleanup_errors=True) as tmp:
            win = subprocess.Popen([TESTWIN, "SC Bench", tmp, "--form", "--front"], stdout=subprocess.PIPE, text=True)
            try:
                handle = int(win.stdout.readline())
                u.SetForegroundWindow(W.HWND(handle))
                time.sleep(0.5)
                if front_pid() not in {win.pid, net.pid, *(p.pid for p in tree(app.pid))}:
                    check(f"task: {text}", False, "skipped: a window that is not ours is in front")
                    continue
                r = ui("bar" if bar else "ask", text)  # without a working bar: the Home page's text box
                ok = good(children(handle))
                check(f"task: {text}", ok, f"{(r.get('ms') or 0) / 1000:.1f} s, said {(r.get('replies') or [''])[-1][:100]!r}" + (f" {r['fail']}" if r.get("fail") else ""))
            finally:
                win.kill()
                win.wait()
    return app


def tray_menu_quit(app):
    check("tray icon window present", "tray_icon_app" in class_names(app.pid), sorted(set(class_names(app.pid))))
    r = ui("menu", "pause")
    check("logo menu: Pause", r.get("paused") is True, r)
    r = ui("menu", "pause")
    check("logo menu: Resume", r.get("paused") is False, r)
    r = ui("menu", "hide")
    check("logo menu: Hide", r.get("hidden") is True, r)
    ui("call", json.dumps(["hide_character", {"on": False}]))
    time.sleep(2)
    # Idle: one minute untouched, then ten seconds of CPU over the whole tree.
    time.sleep(60)
    procs = tree(app.pid)
    for p in procs:
        p.cpu_percent(None)
    time.sleep(10)
    cpu = sum(p.cpu_percent(None) for p in procs if p.is_running()) / psutil.cpu_count()
    by = {}
    for p in procs:
        if p.is_running():
            by[p.name()] = by.get(p.name(), 0) + p.memory_info().private / 2**20
    mem = sum(by.values())
    names = ", ".join(f"{k} {v:.0f}" for k, v in sorted(by.items(), key=lambda x: -x[1]))
    check("idle CPU after 60 s (whole tree, % of all cores)", cpu < 2, f"{cpu:.2f}%")
    check("idle memory after 60 s (private, whole tree)", mem < 600, f"{mem:.0f} MB over {len(procs)} processes (MB: {names})")
    procs = tree(app.pid)
    t = time.time()
    ui("menu", "quit")
    while time.time() - t < 10 and any(alive(p) for p in procs):
        time.sleep(0.1)
    left = [f"{p.pid}" for p in procs if alive(p)]
    mine = [p.info["name"] for p in psutil.process_iter(["name", "exe"]) if (p.info["exe"] or "").startswith(str(INSTALL))]
    check("Quit ends every process within 3 s", not left and not mine and time.time() - t <= 3, f"{time.time() - t:.1f} s, {len(procs)} processes, left {left + mine}")


def alive(p):
    # A process can exit between two psutil calls: that is "gone", not an error.
    try:
        return p.is_running() and p.status() != psutil.STATUS_ZOMBIE
    except psutil.NoSuchProcess:
        return False


def uninstall():
    for p in (DATA, WEBDATA):
        p.mkdir(exist_ok=True)  # made by this run when missing, deleted again in main
    t = time.time()
    subprocess.run([INSTALL / "uninstall.exe", "/S"], timeout=120)
    while (INSTALL / "space-command.exe").exists() and time.time() - t < 60:
        time.sleep(0.5)
    left = [str(p) for p in INSTALL.rglob("*")] if INSTALL.exists() else []
    check("silent uninstall removes the program", not (INSTALL / "space-command.exe").exists() and not left, f"{time.time() - t:.1f} s, left {left[:5]}")
    lnk = list(PROGRAMS.rglob("Space Command*.lnk")) + [p for p in [desktop() / "Space Command.lnk"] if p.exists()]
    check("Start menu and desktop shortcuts removed", not lnk, lnk or "none left")
    check("no Run entry after uninstall", run_key() is None, run_key() or "")
    check("no Apps list entry after uninstall", run_key(UNINST, "DisplayName") is None, run_key(UNINST, "DisplayName") or "")
    # Data goes only when "Delete the application data" is ticked (or /DELETEAPPDATA): %LOCALAPPDATA%\SpaceCommand (hooks.nsh) and app.spacecommand.
    gone = [str(p) for p in (DATA, WEBDATA) if not p.exists()]
    check("silent uninstall keeps the data folders (by design)", not gone, f"gone {gone}" if gone else f"kept {DATA.name}, {WEBDATA.name}")


def refuse():
    if INSTALL.exists():
        sys.exit("Refusing: Space Command is already installed here. This test must not touch the person's own copy.")
    if run_key(UNINST, "DisplayName") or list(PROGRAMS.rglob("Space Command*.lnk")):
        sys.exit("Refusing: Space Command is installed for this user (Apps list or Start menu). Installing again would replace it.")


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    if sys.argv[1] == "--may":  # only the question, needs no screen: release.ps1 asks it before it waits for a turn
        return refuse()
    give_back_run()  # a run that died left the person's startup entry on disk
    setup = Path(sys.argv[1])
    before = {str(p): p.exists() for p in (INSTALL, DATA, WEBDATA)}
    print("before:", before)
    refuse()
    # Data left by other runs is never touched: then this run keeps its data in a temp folder and deletes only that.
    made = [p for p in (DATA, WEBDATA) if not p.exists()]
    tmp = Path(tempfile.mkdtemp(prefix="sc-installed-data-"))
    if len(made) < 2 or len(sys.argv) > 2:
        # LOCALAPPDATA too: the notes vault has no env var of its own and would be the shared one (review 8, #19).
        ISOLATE.update(SC_APP_DATA=str(tmp / "app"), SC_HANDS_DATA=str(tmp / "hands"), WEBVIEW2_USER_DATA_FOLDER=str(tmp / "web"),
                       LOCALAPPDATA=str(tmp))
        print("data folders already exist: this run uses", tmp)
        if len(sys.argv) > 2:  # installer checks only: skip the first-run setup
            (tmp / "app").mkdir()
            (tmp / "app/settings.json").write_text(json.dumps({"first_run": False}))
    app = None
    keep_run()
    try:
        install(setup)
        app = start()
        if app and len(sys.argv) > 2:
            installer_checks(app)
            tray_menu_quit(app)
        elif app:
            setup_and_pages()
            # From here the brain may look at the screen: a full-screen window of ours hides the person's windows.
            net = subprocess.Popen([sys.executable, "-c", "import tkinter as t; r=t.Tk(); r.title('SC Safety net'); r.configure(bg='#202024'); r.attributes('-fullscreen', True); r.mainloop()"])
            time.sleep(1.5)
            try:
                self_edits(app, net)
                app = tasks(app, net)
            finally:
                net.kill()
            if app:
                r = ui("home")
                check("after a real answer Home says Ready", r.get("title") == "Ready" and r.get("status") == "ready", f"title {r.get('title')!r}, status {r.get('status')}")
                tray_menu_quit(app)
    finally:
        if app and app.poll() is None:
            for p in tree(app.pid):
                p.kill()
        if INSTALL.exists():
            uninstall()
        give_back_run()
        import shutil

        for p in (*made, tmp):
            shutil.rmtree(p, ignore_errors=True)
        print("after cleanup:", {str(p): p.exists() for p in (INSTALL, DATA, WEBDATA)})
    print(f"\n{sum(ok for _, ok, _ in results)}/{len(results)} passed\n\n| Check | Result | Numbers |\n|---|---|---|")
    for n, ok, d in results:
        print(f"| {n} | {'pass' if ok else 'FAIL'} | {d.replace('|', '/')[:300]} |")


if __name__ == "__main__":
    main()
