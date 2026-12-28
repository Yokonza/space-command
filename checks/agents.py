"""Tries the app's brain with several AIs on our own test window, and checks the window itself, not the AI's words.
python -I checks/agents.py <folder with the exe files> <runs> brain [brain ...]     brain: "codex", "claude-code:haiku", "ollama:qwen3.5:4b"
python -I checks/agents.py --turn <command ...>     runs a screen test in the screen turn, e.g. --turn cargo test -p sc-hands
python -I checks/agents.py --turn-app <command ...> the same for tests that start our app (the app takes the lock itself)
It moves the real screen for a minute or two. Nothing is sent to anybody except the chosen AI."""
import ctypes, json, os, statistics, subprocess, sys, tempfile, time
from ctypes import wintypes as W
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

u = ctypes.WinDLL("user32")
u.SendMessageW.argtypes = [W.HWND, W.UINT, W.WPARAM, ctypes.c_void_p]
EACH = ctypes.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)


def children(window):
    """Every control of the test window: (class, text, ticked)."""
    out = []

    def each(h, _):
        name, text = ctypes.create_unicode_buffer(64), ctypes.create_unicode_buffer(400)
        u.GetClassNameW(h, name, 64)
        u.SendMessageW(h, 0x0D, 400, text)
        out.append((name.value, text.value, u.SendMessageW(h, 0xF0, 0, None)))
        return True

    u.EnumChildWindows(W.HWND(window), EACH(each), 0)
    return out


def job(p):
    """Puts our child `p` in a job of its own and gives the job: `end_job` ends it and all it started since, and never
    a program of the person whose parent number was reused, as `taskkill /t` can (r35e)."""
    k = ctypes.WinDLL("kernel32")
    k.CreateJobObjectW.restype = W.HANDLE
    k.AssignProcessToJobObject.argtypes = [W.HANDLE, W.HANDLE]
    h = k.CreateJobObjectW(None, None)
    k.AssignProcessToJobObject(h, int(p._handle))
    return h


def end_job(h, p=None):
    k = ctypes.WinDLL("kernel32")
    k.TerminateJobObject.argtypes, k.CloseHandle.argtypes = [W.HANDLE, W.UINT], [W.HANDLE]
    k.TerminateJobObject(h, 1)
    k.CloseHandle(h)
    p and p.kill()  # our own child by its handle, in case the job could not be set


TASKS = [
    ("Turn on Wrap lines in SC Bench.", lambda c: any("Wrap" in t and on == 1 for _, t, on in c)),
    ("In SC Bench, fill in First name: Maya, City: Dhaka, Phone: 5550142.",
     lambda c: all(any(v == t for k, t, _ in c if "EDIT" in k.upper()) for v in ("Maya", "Dhaka", "5550142"))),
    ("Write 'the train leaves at nine' in the text box of SC Bench, then press Bold.",
     lambda c: any("train leaves at nine" in t for k, t, _ in c if "EDIT" in k.upper()) and any("old" in t and "STATIC" in k.upper() for k, t, _ in c)),
]


def run(exe, brain, text, good, keep):
    with tempfile.TemporaryDirectory(prefix="sc-agents-", ignore_cleanup_errors=True) as tmp:
        tmp = Path(tmp)
        app = tmp / "app"
        app.mkdir()
        (app / "vault").mkdir()  # its own notes, never %LOCALAPPDATA%\\SpaceCommand\\memory (review 8, #19)
        (app / "settings.json").write_text(json.dumps({
            "first_run": False, "roles": {"brain": brain}, "fields": {"ollama": {"server": "http://127.0.0.1:11500"}},
            "connections": {brain.split(":")[0]: {"status": "connected", "message": ""}},
            "settings": {"control": {"mode": "act", "trust": "serious", "takeover": False, "blocked": [], "max_steps": 25},
                         "memory": {"vault": str(app / "vault")}}}))
        from theirs import shut_out
        wait_turn()
        shut_out(app / "settings.json")
        win = subprocess.Popen([exe / "testwin.exe", "SC Bench", str(tmp), "--form", "--front"], stdout=subprocess.PIPE, text=True)
        try:
            handle = int(win.stdout.readline())
            env = {**os.environ, "SC_APP_DATA": str(app), "SC_HANDS_DATA": str(tmp / "hands")}
            try:
                # One copy acts on the desktop at a time: wait for our turn, then put our window in front again.
                for _ in range(200):
                    wait_turn()
                    u.SetForegroundWindow(W.HWND(handle))
                    p = subprocess.Popen([exe / "space-command.exe", "--run", text], env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, encoding="utf-8")
                    j = job(p)
                    try:
                        out, err = p.communicate(timeout=120)
                    except subprocess.TimeoutExpired:
                        end_job(j, p)  # the app and the Hands it started
                        out, err = p.communicate()
                        err = "no end after 120 s"
                        break
                    if "already running" not in out + err:
                        break
                    time.sleep(3)
                lines, err = out.splitlines(), err[-300:]
            except OSError as e:
                lines, err = [], str(e)
            (keep / f"{brain.replace(':', '_').replace('/', '_')}-{time.time_ns()}.jsonl").write_text("\n".join([text, *lines, err]), encoding="utf-8")
            events = [json.loads(l) for l in lines if l.startswith("{")]
            # Status lines ("Thinking") are not an answer.
            status = {e["payload"].get("detail") for e in events if e["event"] == "task"}
            replies = [e for e in events if e["event"] == "reply" and e["payload"].get("text", "").strip() and e["payload"]["text"] not in status]
            infra = next((w for w in ("Hands did not start", "already running") if w in "\n".join(lines) + err), None)
            return {"ok": good(children(handle)), "infra": infra, "first": replies[0]["ms"] if replies else None, "end": events[-1]["ms"] if events else None,
                    "said": replies[-1]["payload"]["text"][:110] if replies else "", "err": err.strip()[:160]}
        finally:
            win.kill()
            win.wait()


def wait_turn(limit=None):
    """Waits, touching no window, while another copy holds the acting lock (a holder that has exited does not count).
    With `limit` seconds: False when it is still held then."""
    k = ctypes.WinDLL("kernel32")

    def held():
        m = k.OpenMutexW(0x00100000, False, "Local\\SpaceCommand-acting")
        if not m:
            return False
        k.CloseHandle(m)
        try:
            pid = int((Path(tempfile.gettempdir()) / "SpaceCommand-acting.pid").read_text().strip())
        except (OSError, ValueError):
            return True
        p, code = k.OpenProcess(0x1000, False, pid), ctypes.c_ulong()
        alive = bool(p) and k.GetExitCodeProcess(p, ctypes.byref(code)) and code.value == 259
        p and k.CloseHandle(p)
        return alive

    end = time.time() + limit if limit else None
    while held():
        if end and time.time() > end:
            return False
        time.sleep(2)
    return wait_quiet(end=end)


_last_real = [time.time()]


def _watch_real_input():
    """Low-level hooks see each real key and mouse event; LLKHF/LLMHF_INJECTED marks ones programs made. Since 18 Dec
    something on this PC resets GetLastInputInfo every 0.1 s with no event, so idle is measured from real events only."""
    u, k = ctypes.WinDLL("user32", use_last_error=True), ctypes.WinDLL("kernel32")
    proc = ctypes.WINFUNCTYPE(ctypes.c_ssize_t, ctypes.c_int, W.WPARAM, W.LPARAM)
    u.CallNextHookEx.argtypes = [W.HHOOK, ctypes.c_int, W.WPARAM, W.LPARAM]
    u.CallNextHookEx.restype = ctypes.c_ssize_t
    u.SetWindowsHookExW.argtypes = [ctypes.c_int, proc, W.HINSTANCE, W.DWORD]
    u.SetWindowsHookExW.restype = W.HHOOK
    k.GetModuleHandleW.restype = W.HMODULE

    def make(flags_at, injected):
        def hook(code, wp, lp):
            if code == 0 and not ctypes.cast(lp, ctypes.POINTER(W.DWORD))[flags_at] & injected:
                _last_real[0] = time.time()
            return u.CallNextHookEx(None, code, wp, lp)
        return proc(hook)

    # KBDLLHOOKSTRUCT.flags is DWORD 2 (LLKHF_INJECTED 0x10, LOWER_IL 0x02); MSLLHOOKSTRUCT.flags is DWORD 3 (0x01, 0x02)
    keep = [make(2, 0x12), make(3, 0x03)]
    for kind, fn in zip((13, 14), keep):  # WH_KEYBOARD_LL, WH_MOUSE_LL
        u.SetWindowsHookExW(kind, fn, k.GetModuleHandleW(None), 0)
    msg = W.MSG()
    while u.GetMessageW(ctypes.byref(msg), None, 0, 0) > 0:
        pass


_watcher = []


def wait_quiet(secs=float(os.environ.get("SC_QUIET", 60)), end=None):
    """Waits until the person has not touched mouse or keyboard for `secs`, so a run does not start while they switch
    windows and the app reads one of theirs. False when `end` (a time.time()) passes first."""
    if os.environ.get("SC_BATCH"):
        return True  # screen_batch.py waited already, and ends the step at once when the person comes back
    if not _watcher:
        import threading
        _watcher.append(threading.Thread(target=_watch_real_input, daemon=True))
        _watcher[0].start()
        _last_real[0] = time.time()  # nothing seen yet: wait a full `secs`
    while True:
        idle = time.time() - _last_real[0]
        if idle >= secs:
            return True
        if end and time.time() > end:
            return False
        time.sleep(max(0.5, secs - idle))


LATER = Path("D:/build/logs/screen-todo.jsonl")
# Seconds a helper waits for the screen; the parent's batch (SC_BATCH=1) waits as long as it takes.
WAIT = None if os.environ.get("SC_BATCH") else float(os.environ.get("SC_TURN_WAIT", 180))


def later(kind, cmd):
    """The person is at the PC or another run has the screen: the command goes on the parent's list, so nobody waits."""
    git = lambda *a: subprocess.run(["git", *a], capture_output=True, text=True).stdout.strip()
    row = {"at": time.strftime("%H:%M"), "kind": kind, "cmd": cmd, "folder": os.getcwd(), "commit": git("rev-parse", "--short", "HEAD"),
           "changed": git("status", "--short", "--untracked-files=no").splitlines(), "target": os.environ.get("CARGO_TARGET_DIR")}
    with LATER.open("a", encoding="utf-8") as f:
        f.write(json.dumps(row) + "\n")
    print("SCREEN NOT FREE: the owner is at the PC. This command is on the parent's list and will be run on the merged build. "
          "Do not wait, retry or queue it again: commit, name it as 'screen run pending' in your report, and go on.", flush=True)
    return 75


SCREEN_CMD = "Local\\SpaceCommand-turn-app"  # held by every --turn and --turn-app command for its whole run


def theirs_env():
    try:
        from theirs import for_tests
    except ImportError:  # a Python without psutil: the tests that need the list do not start
        return {}
    return for_tests()


def turn(cmd):
    """Waits for the screen turn, holds the acting lock while `cmd` runs with SC_SCREEN_TURN=1 (screen tests skip
    without it), and gives back its exit code. Also holds SCREEN_CMD, so it never starts between the actions of a
    --turn-app run (whose app frees the acting lock between its own actions)."""
    c = take(SCREEN_CMD, 0xFFFFFFFF if WAIT is None else int(WAIT * 1000))
    if not c:
        return later("--turn", cmd)
    try:
        if not wait_turn(WAIT):
            return later("--turn", cmd)
        h = take("Local\\SpaceCommand-acting") or sys.exit("could not take the screen turn")
        try:
            (Path(tempfile.gettempdir()) / "SpaceCommand-acting.pid").write_text(str(os.getpid()))
            return subprocess.call(cmd, env={**os.environ, "SC_SCREEN_TURN": "1", **theirs_env()})
        finally:
            give(h)
    finally:
        give(c)


def take(name, ms=0xFFFFFFFF):
    """Owns the named mutex (waiting up to `ms`), or None. Abandoned by a holder that died counts as owned."""
    k = ctypes.WinDLL("kernel32")
    k.CreateMutexW.restype = W.HANDLE
    k.WaitForSingleObject.argtypes, k.CloseHandle.argtypes = [W.HANDLE, W.DWORD], [W.HANDLE]
    h = k.CreateMutexW(None, False, name)
    if h and k.WaitForSingleObject(h, ms) in (0, 0x80):
        return h
    h and k.CloseHandle(h)
    return None


def give(h):
    k = ctypes.WinDLL("kernel32")
    k.ReleaseMutex.argtypes, k.CloseHandle.argtypes = [W.HANDLE], [W.HANDLE]
    k.ReleaseMutex(h)
    k.CloseHandle(h)


def turn_app(cmd, lock=SCREEN_CMD):
    """For tests that start our app: waits for the screen turn and sets SC_SCREEN_TURN=1, but leaves the acting lock
    to the app (it takes the lock itself while it acts; holding it here would make the app wait forever). Its own
    `lock` is held for the whole command, so two callers never start their fixtures at once (review 11, #17)."""
    h = take(lock, 0xFFFFFFFF if WAIT is None else int(WAIT * 1000))
    if not h:
        return later("--turn-app", cmd)
    try:
        if not wait_turn(WAIT):
            return later("--turn-app", cmd)
        return subprocess.call(cmd, env={**os.environ, "SC_SCREEN_TURN": "1", **theirs_env()})
    finally:
        give(h)


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    if sys.argv[1:2] in (["--turn"], ["--turn-app"]):
        run = turn if sys.argv[1] == "--turn" else turn_app
        sys.exit(run(sys.argv[2:]) if sys.argv[2:] else "give a command after " + sys.argv[1])
    exe, runs, brains = Path(sys.argv[1]), int(sys.argv[2]), sys.argv[3:]
    keep = Path(tempfile.gettempdir()) / "sc-agents-logs"
    keep.mkdir(exist_ok=True)
    print("| AI | Task | Right | First words | Done | Last words |\n|---|---|---|---|---|---|")
    for brain in brains:
        for i, (text, good) in enumerate(TASKS):
            r = [run(exe, brain, text, good, keep) for _ in range(runs)]
            mid = lambda k: f"{statistics.median(v) / 1000:.1f} s" if (v := [x[k] for x in r if x[k] is not None]) else "-"
            # Every run is in the denominator; one the setup broke is named, not dropped (review 8, #19).
            broke = [x["infra"] for x in r if x["infra"]]
            note = f" (setup broke {len(broke)}: {broke[0]})" if broke else ""
            print(f"| {brain} | {i + 1} | {sum(x['ok'] for x in r)}/{runs}{note} | {mid('first')} | {mid('end')} | {r[-1]['said'] or r[-1]['err']} |", flush=True)


if __name__ == "__main__":
    main()
