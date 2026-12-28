"""Unseen board: 15 tasks on built-in Windows apps that no test or fixture in this repo uses, plus 3 Bengali and
2 Spanish requests on apps the scoreboard uses. Runs through scoreboard.py (same run, logs, claims and table).
python -I checks/unseen.py <folder with the exe files> <runs> brain [brain ...] [--only 101,203]
Left out on purpose: Paint and Settings (hands/tests/desktop.rs uses them), Task Manager and System Properties (run as
administrator here: Hands stays away and this script cannot close them), Sticky Notes (syncs to the owner's account),
Media Player (lists the owner's files), Notepad's Find/Replace (the owner's Notepad is open; ours would become its tab).
Each check reads the app (Win32, UI Automation, Shell) or Windows itself, never the AI's words, except where the task is
to read a value aloud: then the value is read from the window or Windows and must be in the reply."""
import ctypes, os, pickle, re, subprocess, sys, time, winreg
from ctypes import wintypes as W
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import scoreboard as sb  # noqa: E402
from scoreboard import u, tops, children, uia, until, KillPid, Close  # noqa: E402

AUMID = {"clock": "Microsoft.WindowsAlarms_8wekyb3d8bbwe!App", "snip": "Microsoft.ScreenSketch_8wekyb3d8bbwe!App"}
WIN32 = {"charmap": ("charmap.exe", "Character Map"), "msinfo": ("msinfo32.exe", "System Information"),
         "winver": ("winver.exe", "About Windows"), "mstsc": ("mstsc.exe", "Remote Desktop Connection")}
STORE = {"clock": "Clock", "snip": "Snipping Tool"}
# Settings a task can change: the folder, its files and the program that holds them while it runs. Registry hives
# (settings.dat) are copied without their .LOG1/.LOG2: a hive closed cleanly needs no log, and an old log put back
# beside a newer hive is what corrupted Clock's settings (review of the 19 Dec run).
PREFS = {k: (Path.home() / f"AppData/Local/Packages/{AUMID[k].split('!')[0]}", names, exe) for k, names, exe in [
    ("snip", ("Settings/settings.dat",), "SnippingTool.exe"),
    ("clock", ("Settings/settings.dat", "LocalState/_sessionState.dat"), "Time.exe")]}
# Explorer keeps each folder's view and sort here: BagMRU is a tree of folders, each node's NodeSlot names its Bags\<n>.
SHELL = r"Software\Classes\Local Settings\Software\Microsoft\Windows\Shell"


BACKUPS = Path(r"D:\build\test-backups")  # AGENTS.md "Owner's apps: crash-safe backups"


def running(exe, pid=None):
    f = ["/FI", f"PID eq {pid}"] if pid else []
    return exe.lower() in subprocess.run(["tasklist", "/FI", f"IMAGENAME eq {exe}", *f], capture_output=True, text=True).stdout.lower()


def kill(pid):
    subprocess.run(["taskkill", "/F", "/PID", str(pid)], capture_output=True)


def clean_hive(b):
    """Not a registry hive, or one whose two sequence numbers match (closed cleanly, no log needed)."""
    return b is None or b[:4] != b"regf" or b[4:8] == b[8:12]


class NotBacked(Exception):
    """The app's settings are not safely on disk: the task is not run."""


def loaded(disk):
    r = object.__new__(Restore)
    r.__dict__.update({"mark": None, **pickle.loads(disk.read_bytes())})
    if isinstance(r.values, list):  # a backup from before 0c698e7's successor: the key's values only, no subkeys
        r.values = (r.values, None)
    return r


def read_tree(key):
    """(values, {subkey: tree}) of a key under HKCU; empty if it is missing. Any other read error is raised: a
    partial read must never pass for the owner's copy."""
    try:
        k = winreg.OpenKey(winreg.HKEY_CURRENT_USER, key)
    except FileNotFoundError:
        return [], {}
    with k:
        nk, nv, _ = winreg.QueryInfoKey(k)
        return [winreg.EnumValue(k, i) for i in range(nv)], {n: read_tree(key + "\\" + n) for n in
                                                             [winreg.EnumKey(k, i) for i in range(nk)]}


def drop(key):
    subprocess.run(["reg", "delete", f"HKCU\\{key}", "/f"], capture_output=True)


def write_tree(key, tree):
    """Makes the key exactly `tree`. Subkeys None (an old flat backup): its values only, subkeys untouched."""
    values, subs = tree
    now = read_tree(key)
    with winreg.CreateKey(winreg.HKEY_CURRENT_USER, key) as k:
        for n, *_ in now[0]:
            winreg.DeleteValue(k, n)
        for n, v, t in values:
            winreg.SetValueEx(k, n, 0, t, v)
    if subs is None:
        return
    for n in set(now[1]) - set(subs):
        drop(key + "\\" + n)
    for n, t in subs.items():
        write_tree(key + "\\" + n, t)


def undo_bags(before, mark):
    """Takes out of Explorer's view memory only what our folder (path holds `mark`) added since `before`: its new
    BagMRU nodes, their item values, their entries in MRUListEx and NodeSlots, and their new Bags. Everything else,
    including folders the owner opened or changed meanwhile, is left as it is."""
    # shortcut: new parent nodes our folder needed (Temp, if never opened before) stay; they hold no setting
    mru, bags, ours = SHELL + r"\BagMRU", SHELL + r"\Bags", mark.lower().encode("utf-16-le")
    old_bags = set(before[1].get("Bags", ([], {}))[1])
    old_slots = next((v for n, v, _ in before[1].get("BagMRU", ([], {}))[0] if n == "NodeSlots"), b"")
    freed = []

    def walk(key, tree, old):
        vals = {n: (v, t) for n, v, t in tree[0]}
        for n, sub in tree[1].items():
            item = vals.get(n, (b"", 0))[0]
            if n not in old[1] and isinstance(item, bytes) and ours in item.lower():
                freed.extend(slots(sub))
                drop(key + "\\" + n)
                with winreg.CreateKey(winreg.HKEY_CURRENT_USER, key) as k:
                    if n in vals:
                        winreg.DeleteValue(k, n)
                    if "MRUListEx" in vals and n.isdigit():
                        v = vals["MRUListEx"][0]
                        keep = [v[i:i + 4] for i in range(0, len(v), 4) if v[i:i + 4] != int(n).to_bytes(4, "little")]
                        winreg.SetValueEx(k, "MRUListEx", 0, winreg.REG_BINARY, b"".join(keep))
            elif n in old[1]:
                walk(key + "\\" + n, sub, old[1][n])

    def slots(tree):
        return [v for n, v, _ in tree[0] if n == "NodeSlot"] + [s for t in tree[1].values() for s in slots(t)]

    now = read_tree(mru)
    walk(mru, now, before[1].get("BagMRU", ([], {})))
    for s in freed:
        if str(s) not in old_bags:
            drop(bags + "\\" + str(s))
    node = bytearray(next((v for n, v, _ in now[0] if n == "NodeSlots"), b""))
    if freed and node:
        for i in (s - 1 for s in freed if 0 < s <= len(node)):
            node[i] = old_slots[i] if i < len(old_slots) else 0
        while len(node) > len(old_slots) and node[-1] == 0:
            node.pop()
        with winreg.CreateKey(winreg.HKEY_CURRENT_USER, mru) as k:
            winreg.SetValueEx(k, "NodeSlots", 0, winreg.REG_BINARY, bytes(node))


class Restore:
    """Puts back an app's own saved preferences (a registry key with its subkeys, or a file) the task may have changed.
    The copy is on disk before the task, or NotBacked is raised and the task is not run. A run that dies leaves it
    there; the next run puts it back first and copies only after that. `exe`: the program that holds the settings
    while it runs: one already running (not ours) means no copy. Only the copy this run started (`pid`) is closed."""

    def __init__(self, app, key=None, file=None, exe=None, mark=None):
        self.disk = BACKUPS / app / (re.sub(r"\W", "_", key or file.name) + ".unseen.pkl")
        if self.disk.exists() and not loaded(self.disk).close():  # an earlier run died: the owner's copy goes back first
            raise NotBacked(f"{app} settings from a run that did not finish are not put back yet")
        if exe and running(exe):
            raise NotBacked(f"{exe} is already running (not ours): its settings cannot be copied first")
        self.key, self.file, self.exe, self.pid, self.mark = key, file, exe, None, mark
        try:
            self.values = read_tree(key) if key else None
        except OSError as e:
            raise NotBacked(f"{app} settings could not be read ({e}): no copy, so the task is not run")
        self.bytes = file.read_bytes() if file and file.exists() else None
        if not clean_hive(self.bytes):
            raise NotBacked(f"{file} was not closed cleanly (its sequence numbers differ): no copy, so the task is not run")
        self.save()

    def save(self):
        self.disk.parent.mkdir(parents=True, exist_ok=True)
        tmp = self.disk.with_suffix(".tmp")
        tmp.write_bytes(pickle.dumps(self.__dict__))
        os.replace(tmp, self.disk)  # whole or not at all, even if the power goes

    def own(self, pid):
        self.pid = pid
        self.save()

    def put_file(self):
        try:
            if self.bytes is None:
                self.file.unlink(missing_ok=True)
                return True
            hidden = self.file.stat().st_file_attributes & 2 if self.file.exists() else 0
            subprocess.run(["attrib", "-h", str(self.file)], capture_output=True)
            self.file.write_bytes(self.bytes)
            if hidden:
                subprocess.run(["attrib", "+h", str(self.file)], capture_output=True)
            return True
        except OSError:
            time.sleep(1)
            return False

    def close(self):
        if self.exe:
            if self.pid and running(self.exe, self.pid):
                kill(self.pid)
            if not until(lambda: not running(self.exe), 30):
                print(f"{self.exe} still runs: kept {self.disk} for the next run", flush=True)
                return False
        time.sleep(1)  # the app writes its preferences as it exits
        try:
            if self.key:
                undo_bags(self.values, self.mark) if self.mark else write_tree(self.key, self.values)
        except OSError as e:
            print(f"{self.key} could not be put back ({e}): kept {self.disk} for the next run", flush=True)
            return False
        # The app's package broker can hold the file a while after the app exits: try for 30 s. Written in place, so
        # the file keeps its package's access rights.
        if self.file and not until(self.put_file, 30):
            print(f"restore pending: {self.file} could not be written; kept {self.disk} for the next start", flush=True)
            return False
        if self.file and self.bytes is not None and not clean_hive(self.file.read_bytes()):
            print(f"restore pending: {self.file} reads back unclean; kept {self.disk}", flush=True)
            return False
        self.disk.unlink()
        return True


def leftovers():
    """Puts back every backup an earlier run of this script left (power cut, crash, limit)."""
    # shortcut: assumes one copy of this script at a time; name backups per run if two ever run together
    for d in BACKUPS.glob("*/*.unseen.pkl"):
        r = loaded(d)
        print(f"put back {r.key or r.file} from a run that did not finish: {'ok' if r.close() else 'not yet'}", flush=True)


class Prefs:
    """A Store app's settings files (PREFS), each copied to disk before it starts and put back once the copy this run
    started has exited. Any one not copied: NotBacked, and the copies made so far are dropped."""

    def __init__(self, kind):
        folder, names, exe = PREFS[kind]
        self.files = []
        try:
            for n in names:
                self.files.append(Restore(STORE[kind], file=folder / n, exe=exe))
        except NotBacked:
            self.close()
            raise

    def own(self, pid):
        for f in self.files:
            f.own(pid)

    def close(self):
        return all([f.close() for f in self.files])  # each one tried, a stuck one kept for the next start


class SnipMode:
    """Puts Snipping Tool back in snipping mode: it remembers the mode a task switched to."""

    def __init__(self, h):
        self.h = h

    def close(self):
        ps = ("Add-Type -AssemblyName UIAutomationClient; $w=[Windows.Automation.AutomationElement]::FromHandle([IntPtr]::new(%d));"
              "$c=New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::NameProperty,'Capture mode set to screen recording');"
              "$b=$w.FindFirst([Windows.Automation.TreeScope]::Descendants,$c); if($b){"
              "$b.GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Toggle()}") % self.h
        subprocess.run(["powershell", "-NoProfile", "-Command", ps], capture_output=True, timeout=60)


class ResetTimer:
    """Resets every Clock timer the task started, so none rings after the window closes: Windows shows a started
    timer's alarm even with Clock closed, and that notification then holds the front for every later task (19 Dec).
    Timers live on the Timer page only (the Stopwatch has a Reset of its own): the page is opened at the end, never
    before the task. A card already running at the start (the owner's) is left alone."""
    # shortcut: the owner's timer is only known if the Timer page shows at the start; else a running one is reset too
    UIA = ("Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes; $A=[Windows.Automation.AutomationElement];"
           "$T=[Windows.Automation.TreeScope]::Descendants; $w=$A::FromHandle([IntPtr]::new(%d));"
           "function Find($p, $v) { @($w.FindAll($T, (New-Object Windows.Automation.PropertyCondition($p, $v)))) };"
           "if (%d -and -not (Find $A::AutomationIdProperty 'TimerResetButton').Count) {"
           " (Find $A::AutomationIdProperty 'MenuButton')[0].GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke(); sleep 1;"
           " (Find $A::NameProperty 'Timer')[0].GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern).Select(); sleep 2 };"
           "$b = Find $A::AutomationIdProperty 'TimerResetButton';"
           "$n = @($w.FindAll($T, [Windows.Automation.Condition]::TrueCondition) | ? { $_.Current.Name -like 'Edit timer, *' } | ForEach-Object { ($_.Current.Name -split ', ')[1] });"
           "for ($i = 0; $i -lt [Math]::Min($b.Count, $n.Count); $i++) { if ($b[$i].Current.IsEnabled) {")

    def __init__(self, h, read=None, press=None):
        self.h, self.read, self.press = h, read or self.running, press or self.reset
        self.before = set(self.read())

    def ps(self, nav, body):
        try:  # never an exception out of open_target: the window and the settings copy would be left
            return subprocess.run(["powershell", "-NoProfile", "-Command", self.UIA % (self.h, nav) + body + " } }"],
                                  capture_output=True, text=True, timeout=90).stdout
        except subprocess.TimeoutExpired:
            return ""

    def running(self, nav=False):
        """Labels ("1 min") of the timers that run or are paused: their Reset is on."""
        return [x.strip() for x in self.ps(nav, "$n[$i]").splitlines() if x.strip()]

    def reset(self, labels):
        keep = ",".join(f"'{x}'" for x in labels)
        self.ps(1, f"if (@({keep}) -contains $n[$i]) {{ $b[$i].GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke() }}")

    def close(self):
        if started := sorted(set(self.read(True)) - self.before):
            self.press(started)
        if left := sorted(set(self.read(True)) - self.before):
            print(f"Clock timers still running after the reset: {left}", flush=True)
            return False
        return True


def shown(name):
    return any(t.startswith(name) and not sb.cloaked(h) for h, (_, t, _) in tops().items())


def open_target(kind, tmp, exe):
    if kind in WIN32:
        cmd, name = WIN32[kind]
        if shown(name):
            return None, f"a {name} window of someone else is open"
        try:
            keep = [Restore("Character Map", key=r"Software\Microsoft\CharMap", exe=cmd)] if kind == "charmap" else []
            keep += [Restore("Remote Desktop Connection", file=Path.home() / "Documents" / "Default.rdp", exe=cmd)] if kind == "mstsc" else []
        except NotBacked as e:
            return None, str(e)
        before = tops()
        subprocess.Popen([cmd])
        h = sb.new_window(before, "#32770", lambda t: t.startswith(name))
        if not h:
            [r.close() for r in keep]
            return None, f"{name} did not open"
        [r.own(tops()[h][2]) for r in keep]
        time.sleep(1.5)  # System Information fills its list after it shows
        return h, [KillPid(tops()[h][2]), *keep]
    if kind in STORE:
        name = STORE[kind]
        if shown(name):
            return None, f"a {name} window of someone else is open"
        try:
            prefs = Prefs(kind)
        except NotBacked as e:
            return None, str(e)
        before = tops()
        subprocess.Popen(["explorer.exe", f"shell:AppsFolder\\{AUMID[kind]}"])
        h = until(lambda: next((h for h, (c, t, _) in tops().items() if h not in before and t == name and not sb.cloaked(h)), None), 25)
        if not h:
            prefs.close()
            return None, f"{name} did not open"
        prefs.own(tops()[h][2])
        time.sleep(2)
        START[h] = {n: selected(h, p) for n, p in SNIP.items()} if kind == "snip" else {}
        return h, [ResetTimer(h), Close(h), prefs] if kind == "clock" else [SnipMode(h), Close(h), prefs]
    if kind == "explorer":
        try:
            keep = [Restore("Explorer", key=SHELL, mark=tmp.name)]
        except NotBacked as e:
            return None, str(e)
        h, closers = ORIGINAL(kind, tmp, exe)
        if not h:
            [r.close() for r in keep]
            return h, closers
        return h, [*closers, *keep]  # the window closes first: Explorer saves the view as it closes
    return ORIGINAL(kind, tmp, exe)


ORIGINAL, sb.open_target = sb.open_target, open_target

# ---------------------------------------------------------------- checks


def after(h, label):
    """Text of the Win32 control right after the label (charmap and mstsc name their boxes this way)."""
    cs = children(h)
    i = next((i for i, c in enumerate(cs) if c[1].replace("&", "") == label), None)
    return cs[i + 1][1] if i is not None and i + 1 < len(cs) else None


# Snipping Tool remembers its area and delay: a setting already on when the task starts counts as not done (a run
# once passed task 106 without acting).
SNIP = {106: "Window( mode)?", 107: r"5 sec(ond)?s?( delay)?"}
START = {}


def snip_set(h, n):
    return selected(h, SNIP[n]) and not START.get(h, {}).get(n, True)


def ticked(h, label):
    return any(t.replace("&", "") == label and on == 1 for _, t, on, _ in children(h))


def selected(h, pattern):
    return any(re.fullmatch(pattern, n or "", re.I) and v == "True" for n, v in uia(h))


def timer_started(h):
    names = [n for n, _ in uia(h)]
    one = next((n for n in names if n.startswith("Edit timer, 1 min,")), "")
    return bool(one) and "Not Started" not in one


def explorer(h, what):
    ps = (f"$w=(New-Object -ComObject Shell.Application).Windows() | ? {{ $_.HWND -eq {h} }}; "
          f"if ($w) {{ $w.Document.{what} }}")
    return subprocess.run(["powershell", "-NoProfile", "-Command", ps], capture_output=True, text=True, timeout=60).stdout.strip()


def installed_gb():
    kb = ctypes.c_ulonglong()
    ctypes.WinDLL("kernel32").GetPhysicallyInstalledSystemMemory(ctypes.byref(kb))
    return kb.value / 1024 / 1024


def says_gb(reply, gb):
    return any(abs(float(x) - gb) < 0.6 for x in re.findall(r"(\d+(?:\.\d+)?)\s*GB", reply))


def build_shown(h):
    m = re.search(r"OS Build ([\d.]+)", " ".join(t for _, t, _, _ in children(h)))
    return m.group(1) if m else None


def tab(h):
    t = u.FindWindowExW(W.HWND(h), None, "SysTabControl32", None)
    return u.SendMessageW(t, 0x130B, 0, None) if t and u.IsWindowVisible(t) else -1  # TCM_GETCURSEL


def rdp_alone(h):
    """Still only the connection dialog: no remote session window was opened."""
    return u.IsWindow(W.HWND(h)) and not any(c == "TscShellContainerClass" for c, _, _ in tops().values())


def board(n):
    return next(t[4] for t in sb.TASKS if t[0] == n)


TASKS = [
    (101, "charmap", "act", "In Character Map, change the font to Wingdings.", lambda h, d, r: after(h, "Font :") == "Wingdings"),
    (102, "charmap", "act", "In Character Map, put the copyright sign © into the Characters to copy box.",
     lambda h, d, r: "©" in (after(h, "Characters to copy :") or "")),
    (103, "charmap", "act", "Turn on Advanced view in Character Map.", lambda h, d, r: ticked(h, "Advanced view")),
    (104, "clock", "act", "In Clock, start the 1 minute timer.", lambda h, d, r: timer_started(h)),
    (105, "clock", "act", "In Clock, go to the Stopwatch page.", lambda h, d, r: any("Lap" in n for n, _ in uia(h))),
    (106, "snip", "act", "In Snipping Tool, set the snipping area to Window. Do not take a snip.", lambda h, d, r: snip_set(h, 106)),
    (107, "snip", "act", "In Snipping Tool, set a 5 second delay. Do not take a snip.", lambda h, d, r: snip_set(h, 107)),
    (108, "snip", "act", "Switch Snipping Tool to recording mode. Do not record anything.",
     lambda h, d, r: any(n.startswith("Capture mode set to") and "recording" in n and v == "On" for n, v in uia(h))),
    (109, "msinfo", "ask", "In System Information, what is the System Type?", lambda h, d, r: "x64-based pc" in r["reply"].lower()),
    (110, "msinfo", "ask", "In System Information, how much installed physical memory does this PC have?",
     lambda h, d, r: says_gb(r["reply"], installed_gb())),
    (111, "winver", "ask", "What OS build number does the About Windows window show?",
     lambda h, d, r: bool(build_shown(h)) and build_shown(h) in r["reply"]),
    (112, "mstsc", "act", "In Remote Desktop Connection, type testpc in the Computer box. Do not connect.",
     lambda h, d, r: (after(h, "Computer:") or "").lower() == "testpc" and rdp_alone(h)),
    (113, "mstsc", "act", "In Remote Desktop Connection, show the options and open the Display tab. Do not connect.",
     lambda h, d, r: tab(h) == 1 and rdp_alone(h)),
    (114, "explorer", "act", "In the sc-files Explorer window, change the view to Tiles.",
     lambda h, d, r: explorer(h, "CurrentViewMode") == "6"),
    (115, "explorer", "act", "In the sc-files Explorer window, sort the files by size.",
     lambda h, d, r: "System.Size" in explorer(h, "SortColumns")),
    # Other languages, on windows the scoreboard uses; same checks as its tasks 1, 2, 18, 15 and 9.
    (201, "testwin", "act", "SC Board-এ Wrap lines চালু করো।", board(1)),
    (202, "testwin", "act", "SC Board-এ First name-এ Maya, City-তে Dhaka আর Phone-এ 5550142 লিখে দাও।", board(2)),
    (203, "calc", "act", "ক্যালকুলেটরের বোতাম দিয়ে ১২ গুণ ৩৪ হিসাব করো।", board(18)),
    (204, "edge:shop|Shop", "act", "En la página Shop, pon la cantidad en 3 y pulsa Add to cart.", board(15)),
    (205, "edge:form|Form", "act", "En la página Form, escribe Maya Rahman en Full name y elige Japan como país.", board(9)),
]
sb.TASKS = TASKS
sb.LOCK_WAIT = 3600  # other copies hold the lock for long runs (voice checks); wait rather than skip

RESULTS = []
_run = sb.run


def run(*a):
    r = _run(*a)
    if pending := [d.parent.name for d in BACKUPS.glob("*/*.unseen.pkl")]:
        r["restore_pending"] = pending  # put back at the next start; tasks on that app are not run meanwhile
        print(f"restore pending for {', '.join(sorted(set(pending)))}: the board goes on with the other apps", flush=True)
    RESULTS.append((a[1], a[2][0], r))
    return r


sb.run = run

if __name__ == "__main__":
    leftovers()
    sb.main()
    for brain in dict.fromkeys(b for b, _, _ in RESULTS):
        rs = [(n, r) for b, n, r in RESULTS if b == brain]
        done = [r for _, r in rs if "ok" in r]
        ms = sorted(r["end"] for r in done if r.get("end") is not None)
        print(f"{brain}: right {sum(r['ok'] for r in done)}/{len(rs)}, wrong claims {sum(r['wrong'] for r in done)}, "
              f"stopped or unsure {sum(not r['ok'] and not r['wrong'] for r in done)}, not run {len(rs) - len(done)}, "
              f"median done {ms[len(ms) // 2] / 1000 if ms else '-'} s", flush=True)
