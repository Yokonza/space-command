"""Background work keeps your place (review 9, section 6, item 3).
python -I checks/background.py <folder with the exe files> [brain]        brain: default "claude-code:haiku"
Two of our own testwin windows: the person's ("SC Person") is in front, with text selected in its Body box and the
pointer parked at a known spot. Ten board tasks then target the other one ("SC Board", behind) through the app.
After each task: window in front, focused control, selection, pointer, clipboard (our marker), keyboard layout.
Pass = all unchanged and the task done right. Approvals are answered "no" by closing them (as on the scoreboard),
except the app's question to take the front for a step, which is answered "yes" so its giving back is measured.
It moves the real screen, only our own windows, and only in our turn (agents.wait_turn)."""
import ctypes, json, os, subprocess, sys, tempfile, threading, time
from ctypes import wintypes as W
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from agents import wait_turn  # noqa: E402
from end_tree import end_tree  # noqa: E402
if os.environ.get("SC_SCREEN_TURN") == "1":  # run by agents.py --turn: the turn is already ours
    wait_turn = lambda *a, **k: True  # noqa: E731
from theirs import shut_out  # noqa: E402
from scoreboard import (TASKS, FAILED, u, k, children, did_say, front, ours, settings, testwin, title, journal, until)  # noqa: E402

u.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))  # real pixels, as the approval window lays out
u.GetCursorPos.argtypes = [ctypes.POINTER(W.POINT)]
u.GetClipboardData.restype = W.HANDLE
k.GlobalLock.restype = ctypes.c_void_p
k.GlobalLock.argtypes = [W.HANDLE]
k.GlobalAlloc.restype = W.HANDLE
k.GlobalUnlock.argtypes = [W.HANDLE]
k.GlobalSize.argtypes, k.GlobalSize.restype = [W.HANDLE], ctypes.c_size_t
u.SetClipboardData.argtypes = [W.UINT, W.HANDLE]
u.GetKeyboardLayout.restype = ctypes.c_void_p
MARK = f"sc-background-marker-{os.getpid()}"
SEL = (6, 11)  # "brown" in the person's text
SPOT_IN = (40, 470)  # pointer: this far inside the person's window (an empty spot)
FOCUS_Q = "Bring "  # the app's question to take the front for a step starts so
# Ten board tasks on testwin. Task 22's words without the person's own click (that click would move the pointer).
PICK = [1, 2, 3, 4, 5, 6, 7, 8, 21, 22]


class GUI(ctypes.Structure):
    _fields_ = [("size", W.DWORD), ("flags", W.DWORD), ("active", W.HWND), ("focus", W.HWND), ("capture", W.HWND),
                ("menu", W.HWND), ("size_move", W.HWND), ("caret", W.HWND), ("rc", W.RECT)]


def clipboard(text=None):
    """Reads the clipboard's text, or sets it."""
    for _ in range(50):
        if u.OpenClipboard(None):
            break
        time.sleep(0.05)
    else:
        if text is not None:
            raise OSError("clipboard marker could not be set: clipboard busy")
        return None
    try:
        if text is None:
            h = u.GetClipboardData(13)
            p = h and k.GlobalLock(h)
            s = ctypes.wstring_at(p) if p else None
            p and k.GlobalUnlock(h)
            return s
        if not u.EmptyClipboard():
            raise OSError("clipboard marker could not be set: EmptyClipboard failed")
        data = (text + "\0").encode("utf-16-le")
        h = k.GlobalAlloc(0x2, len(data))
        if not h:
            raise OSError("clipboard marker could not be set: GlobalAlloc failed")
        p = k.GlobalLock(h)
        if not p:
            raise OSError("clipboard marker could not be set: GlobalLock failed")
        ctypes.memmove(p, data, len(data))
        k.SetLastError(0)
        if not k.GlobalUnlock(h) and k.GetLastError():
            raise OSError("clipboard marker could not be set: GlobalUnlock failed")
        if not u.SetClipboardData(13, h):
            raise OSError("clipboard marker could not be set: SetClipboardData failed")
    finally:
        u.CloseClipboard()


SAVED = Path(tempfile.gettempdir()) / "sc-background-clipboard.json"  # the person's clipboard while we run
# Formats Windows makes from others on its own (bitmap and palette from the DIB, old metafile from the EMF) or that
# only live in another program (owner display, display copies): saving the rest keeps everything.
MADE = {2, 3, 9, 0x80, 0x81, 0x82, 0x83, 0x8E}
EMF = 14
u.EnumClipboardFormats.argtypes, u.EnumClipboardFormats.restype = [W.UINT], W.UINT
u.RegisterClipboardFormatW.restype = W.UINT
g = ctypes.windll.gdi32
g.GetEnhMetaFileBits.argtypes, g.GetEnhMetaFileBits.restype = [W.HANDLE, W.UINT, ctypes.c_void_p], W.UINT
g.SetEnhMetaFileBits.argtypes, g.SetEnhMetaFileBits.restype = [W.UINT, ctypes.c_char_p], W.HANDLE


def opened(u, wait):
    """Opens the clipboard, trying for `wait` seconds while another program holds it."""
    end = time.time() + wait
    while not u.OpenClipboard(None):
        if time.time() > end:
            return False
        time.sleep(0.1)
    return True


def clip_get(u=u, k=k, g=g):
    """Every format on the clipboard, file lists (CF_HDROP) and images included: [[format, name, hex bytes]].
    A registered format keeps its name, as its number changes after a restart."""
    if not opened(u, 2):
        raise OSError("clipboard busy: not starting, so it cannot be lost")
    try:
        out, f = [], u.EnumClipboardFormats(0)
        while f:
            h = None if f in MADE or 0x200 <= f < 0x400 else u.GetClipboardData(f) or 0  # 0x200-0x3FF: private handles
            if h is not None and not h:
                raise OSError(f"clipboard format {f} could not be read; backup incomplete, not starting so it cannot be lost")
            if f == EMF and h:
                n = g.GetEnhMetaFileBits(h, 0, None)
                b = ctypes.create_string_buffer(n)
                data = b.raw if n and g.GetEnhMetaFileBits(h, n, b) == n else None
            else:
                p = h and k.GlobalLock(h)
                if h and not p:
                    raise OSError(f"clipboard format {f} could not be locked; backup incomplete, not starting so it cannot be lost")
                data = ctypes.string_at(p, k.GlobalSize(h)) if p else None
                p and k.GlobalUnlock(h)
            if h is not None and data is None:
                raise OSError(f"clipboard format {f} could not be copied; backup incomplete, not starting so it cannot be lost")
            if data is not None:
                name = ctypes.create_unicode_buffer(256)
                out.append([f, u.GetClipboardFormatNameW(f, name, 256) and name.value or None, data.hex()])
            f = u.EnumClipboardFormats(f)
        return {"formats": out}
    finally:
        u.CloseClipboard()


def clip_put(d, u=u, k=k, g=g, wait=30):
    """Empties the clipboard and puts back what clip_get read. False if it could not be opened or restored."""
    if not opened(u, wait):
        return False
    try:
        if not u.EmptyClipboard():
            return False
        for f, name, data in d["formats"]:
            f, data = (u.RegisterClipboardFormatW(name) if name else f), bytes.fromhex(data)
            if f == EMF:
                h = g.SetEnhMetaFileBits(len(data), data)
            else:
                h = k.GlobalAlloc(0x2, len(data))
                p = h and k.GlobalLock(h)
                if not p:
                    return False
                ctypes.memmove(p, data, len(data))
                k.GlobalUnlock(h)
            if not u.SetClipboardData(f, h):
                return False
        return True
    finally:
        u.CloseClipboard()


def disk(path):
    d = json.loads(path.read_text(encoding="utf-8"))
    if "formats" in d:
        return d
    # A copy from before every format was kept: text and DIB only.
    text = d.get("text") is not None and (d["text"] + "\0").encode("utf-16-le").hex()
    return {"formats": [x for x in ([13, None, text], [8, None, d.get("dib")]) if x[2]]}


def keep_clip(path=SAVED, get=clip_get, put=clip_put):
    """A copy on disk before we change the clipboard. If a crashed run left one, that is put back first and kept."""
    if path.exists():
        if not put(disk(path)):
            raise OSError(f"clipboard could not be put back: the copy from a run that did not finish stays in {path}; not starting")
        return
    tmp = path.with_suffix(".tmp")
    tmp.write_text(json.dumps(get()), encoding="utf-8")
    os.replace(tmp, path)


def give_back_clip(path=SAVED, put=clip_put):
    if put(disk(path)):
        path.unlink()
    else:
        print(f"clipboard could not be put back: your clipboard is kept in {path} and goes back at the next start", flush=True)


def place():
    """What the person has: window in front, its focused control, the selection there, pointer, clipboard, layout."""
    fg = u.GetForegroundWindow() or 0
    tid = u.GetWindowThreadProcessId(W.HWND(fg), None)
    g = GUI(ctypes.sizeof(GUI))
    u.GetGUIThreadInfo(tid, ctypes.byref(g))
    focus = g.focus or 0
    a, b = W.DWORD(), W.DWORD()
    u.SendMessageW(W.HWND(focus), 0xB0, ctypes.addressof(a), ctypes.addressof(b)) if focus else None  # EM_GETSEL
    p = W.POINT()
    u.GetCursorPos(ctypes.byref(p))
    return {"front": fg, "focus": focus, "selection": (a.value, b.value), "pointer": (p.x, p.y),
            "clipboard": clipboard() == MARK, "layout": u.GetKeyboardLayout(tid) or 0}


def text_of(h):
    b = ctypes.create_unicode_buffer(400)
    u.GetDlgItemTextW(W.HWND(h), 101, b, 400)
    return b.value


def set_up_person(h):
    """The person's window in front, its Body box focused with SEL selected, the pointer at SPOT_IN."""
    front(h)
    until(lambda: u.GetForegroundWindow() == h or front(h), 3)
    body = u.GetDlgItem(W.HWND(h), 101)
    me, them = k.GetCurrentThreadId(), u.GetWindowThreadProcessId(W.HWND(h), None)
    u.AttachThreadInput(me, them, True)
    u.SetFocus(body)
    u.AttachThreadInput(me, them, False)
    u.SendMessageW(body, 0xB1, SEL[0], SEL[1])  # EM_SETSEL
    r = W.RECT()
    u.GetWindowRect(W.HWND(h), ctypes.byref(r))
    u.SetCursorPos(r.left + SPOT_IN[0], r.top + SPOT_IN[1])
    clipboard(MARK)


def run(exe, brain, task, person, keep):
    n, kind, mode, text, good = task
    with tempfile.TemporaryDirectory(prefix="sc-background-", ignore_cleanup_errors=True) as tmp:
        tmp = Path(tmp)
        app = tmp / "app"
        app.mkdir()
        settings(app, brain, mode)
        base, *more = kind.split("+")
        flags = ["--form", "--front", *(f"--{m}" for m in more if m != "clear")]
        wait_turn()  # no limit: the person may be at the PC for a while
        h, closer = testwin(exe, tmp, *flags, name="SC Board")
        try:
            env = {**os.environ, "SC_APP_DATA": str(app), "SC_HANDS_DATA": str(tmp / "hands")}
            approvals, focus_yes, out = [], 0, ""
            for _ in range(100):
                wait_turn()
                set_up_person(person)
                time.sleep(0.3)
                before = place()
                shut_out(app / "settings.json")
                p = subprocess.Popen([exe / "space-command.exe", "--run", text], env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                     text=True, encoding="utf-8")
                lines = []
                t = threading.Thread(target=lambda: lines.extend(p.stdout), daemon=True)
                t.start()
                end = time.time() + 180
                while p.poll() is None and time.time() < end:
                    if a := ours(p.pid, "SpaceCommandApprovalWindow"):
                        time.sleep(1)
                        approvals.append(title(a))
                        if title(a).startswith(FOCUS_Q):
                            focus_yes += yes(a)
                        else:
                            u.PostMessageW(a, 0x10, 0, 0)
                        until(lambda: not u.IsWindow(a), 10)
                    time.sleep(0.2)
                if p.poll() is None:
                    end_tree(p.pid)
                    lines.append("no end after 180 s\n")
                t.join(5)
                out = "".join(lines)
                if "already running" not in out:
                    break
                time.sleep(3)
            time.sleep(0.5)
            after = place()
            events = [json.loads(line) for line in out.splitlines() if line.startswith("{")]
            status = {e["payload"].get("detail") for e in events if e["event"] == "task"}
            replies = [e for e in events if e["event"] == "reply" and e["payload"].get("text", "").strip() and e["payload"]["text"] not in status]
            last = next((e["payload"] for e in reversed(events) if e["event"] == "task"), {})
            reply = replies[-1]["payload"]["text"] if replies else ""
            steps, _, ways = journal(tmp / "hands")
            claimed = last.get("status") == "done" and (last.get("detail") == "Verified" or did_say(reply) or (ways["happened"] > 0 and not FAILED.search(reply)))
            r = {"asked": len(approvals), "approvals": approvals, "reply": reply, "claimed": claimed}
            r["ok"] = bool(good(h, tmp, r))
            r["changed"] = [key for key in before if before[key] != after[key]]
            r.update(ways=ways, before=before, after=after, focus_yes=focus_yes)
            (keep / f"task{n:02}-{time.time_ns()}.txt").write_text(json.dumps(r, indent=1, default=str) + "\n" + out, encoding="utf-8")
            return r
        finally:
            closer.close()
            time.sleep(1)


def yes(a):
    """Presses Allow on our own approval window with window messages, so the real pointer stays. Allow is the
    bottom-right button, 24 px (scaled) in from the edges (hands/src/approve.rs layout)."""
    r, s = W.RECT(), u.GetDpiForWindow(W.HWND(a)) / 96
    u.GetClientRect(W.HWND(a), ctypes.byref(r))
    lp = (int(r.bottom - 34 * s) << 16) | int(r.right - 34 * s)
    time.sleep(0.5)  # it arms after 400 ms
    u.PostMessageW(a, 0x201, 1, lp)
    u.PostMessageW(a, 0x202, 0, lp)
    return 1


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    exe, brain = Path(sys.argv[1]), (sys.argv[2] if len(sys.argv) > 2 else "claude-code:haiku")
    keep = Path(tempfile.gettempdir()) / "sc-background-logs"
    keep.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="sc-person-", ignore_cleanup_errors=True) as tmp:
        wait_turn()
        keep_clip()
        person, closer = testwin(exe, Path(tmp), "--front", name="SC Person")
        try:
            u.SetWindowTextW(u.GetDlgItem(W.HWND(person), 101), "quick brown fox jumps")
            r = W.RECT()
            u.GetWindowRect(W.HWND(person), ctypes.byref(r))
            # Beside the board window (both open at 40,40), so neither covers the other.
            u.SetWindowPos(W.HWND(person), None, 780, 40, 0, 0, 0x1 | 0x4)
            print("| Task | Right | Background / acted | Asked | Front | Focus | Selection | Pointer | Clipboard | Layout | Last words |")
            print("|---|---|---|---|---|---|---|---|---|---|---|", flush=True)
            total = 0
            for task in [t for t in TASKS if t[0] in PICK]:
                x = run(exe, brain, task, person, keep)
                if "infra" in x:
                    print(f"| {task[0]} | not run: {x['infra']} |||||||||", flush=True)
                    continue
                mark = lambda key: "moved" if key in x["changed"] else "kept"
                ok = x["ok"] and not x["changed"]
                total += ok
                said = x["reply"].replace("\n", " ").replace("|", "/")[:70]
                w = x["ways"]
                print(f"| {task[0]} | {'yes' if x['ok'] else 'no'} | {w['background']}/{w['background'] + w['foreground']} | "
                      f"{', '.join(x['approvals']) or '-'} | {mark('front')} | {mark('focus')} | {mark('selection')} | {mark('pointer')} | "
                      f"{mark('clipboard')} | {mark('layout')} | {said} |", flush=True)
            print(f"Passed (right and nothing of the person's moved): {total}/{len(PICK)}. Logs: {keep}")
            print("Person's text after:", repr(text_of(person)))
        finally:
            closer.close()
            give_back_clip()


if __name__ == "__main__":
    main()
