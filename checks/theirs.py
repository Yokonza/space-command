"""The person's programs are shut out of every check that starts the app: `shut_out(settings.json)` just before the app
starts puts them on its "never touch" list (r40b: a check wrote in the person's own chat, open in their browser)."""
import ctypes, json, os
from ctypes import wintypes as W
from pathlib import Path

import psutil

u = ctypes.WinDLL("user32")
EACH = ctypes.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)


def theirs():
    """Every program with a window open now that this check did not start. Their Edge cannot be told from ours by its
    program, so with one open nothing runs."""
    pids = set()

    def each(h, _):
        p = W.DWORD()
        u.GetWindowThreadProcessId(W.HWND(h), ctypes.byref(p))
        if u.IsWindowVisible(W.HWND(h)) and u.GetWindowTextLengthW(W.HWND(h)):
            pids.add(p.value)
        return True

    u.EnumWindows(EACH(each), 0)
    pids -= {c.pid for c in psutil.Process().children(recursive=True)}
    names = {psutil.Process(p).name() for p in pids}  # outside `each`, which hides errors: one we cannot name stops the run
    if not names or "msedge.exe" in {n.lower() for n in names}:
        raise RuntimeError("the person has Edge open, or their windows cannot be told: not run")
    return sorted(names)


def shut_out(path):
    """Adds them to the settings file the app is about to start with (made when there is none yet)."""
    path = Path(path)
    st = json.loads(path.read_text(encoding="utf-8")) if path.exists() else {}
    control = st.setdefault("settings", {}).setdefault("control", {})
    control["blocked"] = sorted({*control.get("blocked", []), *theirs()})
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(st), encoding="utf-8")


def for_tests():
    """The same list for a Rust test in a screen turn (app/tests/mcp.rs); without it that test does not start."""
    try:
        return {"SC_THEIRS": json.dumps(theirs())}
    except (RuntimeError, psutil.Error):
        return {}
