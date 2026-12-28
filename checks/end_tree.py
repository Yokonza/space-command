"""Ends a program we started and what it started: python -I checks/end_tree.py <pid>, or end_tree(pid) from a script.
A child counts only when it started after its parent. `taskkill /t` goes by the parent's number alone, and Windows gives
the number of an ended program to a new one: it could end a program of the person (22 Dec)."""
import ctypes, sys
from ctypes import wintypes as W

k = ctypes.WinDLL("kernel32")
k.CreateToolhelp32Snapshot.restype = k.OpenProcess.restype = W.HANDLE
k.Process32FirstW.argtypes = k.Process32NextW.argtypes = [W.HANDLE, ctypes.c_void_p]
k.GetProcessTimes.argtypes = [W.HANDLE] + [ctypes.c_void_p] * 4
k.TerminateProcess.argtypes, k.CloseHandle.argtypes = [W.HANDLE, W.UINT], [W.HANDLE]


class Entry(ctypes.Structure):
    _fields_ = [("size", W.DWORD), ("use", W.DWORD), ("pid", W.DWORD), ("heap", ctypes.c_size_t), ("module", W.DWORD),
                ("threads", W.DWORD), ("parent", W.DWORD), ("prio", ctypes.c_long), ("flags", W.DWORD), ("exe", ctypes.c_wchar * 260)]


def born(pid):
    """When it started, or None when it is gone or not ours to look at."""
    h = k.OpenProcess(0x1000, False, pid)
    if not h:
        return None
    t = (ctypes.c_ulonglong * 4)()
    ok = k.GetProcessTimes(h, *[ctypes.byref(t, 8 * i) for i in range(4)])
    k.CloseHandle(h)
    return t[0] if ok else None


def parents():
    """{pid: parent's number} of every process."""
    snap, e, out = k.CreateToolhelp32Snapshot(2, 0), Entry(), {}
    e.size = ctypes.sizeof(Entry)
    ok = k.Process32FirstW(snap, ctypes.byref(e))
    while ok:
        out[e.pid] = e.parent
        ok = k.Process32NextW(snap, ctypes.byref(e))
    k.CloseHandle(snap)
    return out


def tree(pid, parent, born):
    """`pid` and its real children, parents first."""
    out = [pid]
    for p in out:
        at = born(p)
        out += [c for c, up in parent.items() if up == p and c not in out and at is not None and (born(c) or 0) >= at]
    return out


def end_tree(pid):
    for p in tree(pid, parents(), born):
        h = k.OpenProcess(1, False, p)
        if h:
            k.TerminateProcess(h, 1)
            k.CloseHandle(h)


if __name__ == "__main__":
    end_tree(int(sys.argv[1]))
