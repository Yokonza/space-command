"""r39o: a weak PC, pretended for one process tree, beside this PC as it is.
py -3.14 -I checks/weak.py <release folder> <weak|here> <part,part|all> [rounds]
Weak = one Windows job: 2 processors (affinity), a hard cap on processor time, 4 GB of memory for the tree, and
SC_FAKE_RAM_MB=4096, SC_FAKE_CORES=4 (a 2015 laptop: 2 cores, 4 threads). A 2015 i5-5200U core does about 0.36 of a
Ryzen 7500F core, so the cap is 0.72 of one core for the tree and 0.36 with one processor for the one-thread parts.
Windows of ours open on a hidden desktop only; no key, mouse or loud sound. Ends only its own job."""
import ctypes as C, json, os, re, shutil, statistics, subprocess, sys, tempfile, time
from ctypes import wintypes as W
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
REL, HOW = Path(sys.argv[1]), sys.argv[2]
PARTS, ROUNDS = sys.argv[3], int(sys.argv[4]) if len(sys.argv) > 4 else 3
MODELS, MORE = Path("E:/sc-docs-models/app"), Path("F:/sc-voice-models")
CORE = 0.36
k, u = C.WinDLL("kernel32", use_last_error=True), C.WinDLL("user32", use_last_error=True)
for f in (k.CreateJobObjectW, u.CreateDesktopW):
    f.restype = W.HANDLE
u.CreateDesktopW.argtypes = [W.LPCWSTR, C.c_void_p, C.c_void_p, W.DWORD, W.DWORD, C.c_void_p]


class Basic(C.Structure):
    _fields_ = [("a", C.c_int64), ("b", C.c_int64), ("flags", W.DWORD), ("mn", C.c_size_t), ("mx", C.c_size_t),
                ("active", W.DWORD), ("affinity", C.c_size_t), ("prio", W.DWORD), ("sched", W.DWORD)]


class Ext(C.Structure):
    _fields_ = [("basic", Basic), ("io", C.c_uint64 * 6), ("pm", C.c_size_t), ("jm", C.c_size_t), ("ppeak", C.c_size_t), ("jpeak", C.c_size_t)]


class Startup(C.Structure):
    _fields_ = [("cb", W.DWORD), ("r", W.LPWSTR), ("desk", W.LPWSTR), ("title", W.LPWSTR), ("n", W.DWORD * 8), ("show", W.WORD),
                ("r2", W.WORD), ("p", C.c_void_p), ("i", W.HANDLE), ("o", W.HANDLE), ("e", W.HANDLE)]


class Proc(C.Structure):
    _fields_ = [("h", W.HANDLE), ("t", W.HANDLE), ("pid", W.DWORD), ("tid", W.DWORD)]


DESK = f"sc-weak-{os.getpid()}"
desk = u.CreateDesktopW(DESK, None, None, 0, 0x10000000, None)


class Run:
    """One program, held before its first instruction until it is in its job."""

    def __init__(self, cmd, env=None, one=False):
        self.job = W.HANDLE(k.CreateJobObjectW(None, None))
        e = Ext()
        e.basic.flags = 0x2000  # ends with the job
        env = {**os.environ, **(env or {})}
        if HOW == "weak":
            e.basic.flags |= 0x10 | 0x200
            e.basic.affinity, e.jm = (0x100 if one else 0x500), 4 << 30  # two real cores, not two halves of one
            rate = (W.DWORD * 2)(0x1 | 0x4, round(10000 * CORE * (1 if one else 2) / os.cpu_count()))
            self.ok(k.SetInformationJobObject(self.job, 15, rate, 8))
            env |= {"SC_FAKE_RAM_MB": "4096", "SC_FAKE_CORES": "4"}
        self.ok(k.SetInformationJobObject(self.job, 9, C.byref(e), C.sizeof(e)))
        self.out = tempfile.TemporaryFile()
        import msvcrt
        h = msvcrt.get_osfhandle(self.out.fileno())
        os.set_handle_inheritable(h, True)
        s = Startup(cb=C.sizeof(Startup), desk="winsta0\\" + DESK, i=None, o=h, e=h)
        s.n[7] = 0x100  # its output goes to our file
        self.p = Proc()
        block = C.create_unicode_buffer("".join(f"{a}={b}\0" for a, b in sorted(env.items(), key=lambda x: x[0].upper())) + "\0")
        line = C.create_unicode_buffer(subprocess.list2cmdline([str(c) for c in cmd]))
        self.ok(k.CreateProcessW(None, line, None, None, True, 0x4 | 0x400 | 0x08000000, block, str(REL), C.byref(s), C.byref(self.p)))
        self.ok(k.AssignProcessToJobObject(self.job, W.HANDLE(self.p.h)))
        self.t = time.perf_counter()
        k.ResumeThread(W.HANDLE(self.p.t))

    def ok(self, r):
        if not r:
            raise C.WinError(C.get_last_error())

    def wait(self, limit=300):
        k.WaitForSingleObject(W.HANDLE(self.p.h), int(limit * 1000))
        took = time.perf_counter() - self.t
        self.out.seek(0)
        text = self.out.read().decode("utf-8", "replace")
        peak = self.peak()
        self.end()
        return text, took, peak

    def peak(self):
        e = Ext()
        self.ok(k.QueryInformationJobObject(self.job, 9, C.byref(e), C.sizeof(e), None))
        return e.jpeak / 2**20

    def end(self):
        k.TerminateJobObject(self.job, 0)
        for h in (self.p.h, self.p.t):
            k.CloseHandle(W.HANDLE(h))
        k.CloseHandle(self.job)


def app(voice):
    """The app as far as it goes without a window (`--check`): settings, Hands, hearing and voice ready. The window
    itself needs the acting lock (the screen turn), so it is `checks/light.py`'s."""
    def go(tmp):
        data = Path(tempfile.mkdtemp(dir=tmp))
        (data / "app").mkdir()
        have = [i for i in ("moonshine-tiny-int8", voice) if (MODELS / i).exists()]
        (data / "app/settings.json").write_text(json.dumps({
            "first_run": False, "settings_rev": 5, "models_dir": str(MODELS), "roles": {"hear": "moonshine-tiny-int8", "speak": voice},
            "downloads": {i: {"done": 1, "total": 1, "status": "ready"} for i in have}, "settings": {"voice": {"volume": 0.0}}}))
        out, took, peak = Run([REL / "space-command.exe", "--check"], {"SC_APP_DATA": str(data / "app"), "SC_HANDS_DATA": str(data / "hands")}).wait(50)
        if "hears with moonshine" not in out:
            sys.exit(out[-900:])
        return {"ready_ms": took * 1000, "peak_mb": peak}
    return go


def nums(text):
    return {a: float(b) for a, b in re.findall(r"(\w+) ([\d.]+)", text)}


ORDER = "Open the downloads folder and then open the calculator."


def clips(tmp):
    """One spoken order of 3 s, in our own voice, as `sc-voice-cli bench` wants it (six times: the cap lets the first ones run ahead, so `slowest_ms` is the honest one)."""
    d = Path(tmp) / "clips"
    if not d.exists():
        d.mkdir()
        subprocess.run([REL / "sc-voice-cli.exe", "tts", next((MODELS / "piper-lessac-medium").glob("vits*")), d / "a.wav", ORDER], check=True, capture_output=True)
        (d / "sentences.tsv").write_text(f"a.wav\t{ORDER}\n" * 6)
        print("clip", round((d / "a.wav").stat().st_size / 32000, 1), "s")
    return d


def hear(model):
    def go(tmp):
        cli = [REL / "sc-voice-cli.exe", "bench", clips(tmp), model.name, next((p for p in model.iterdir() if p.is_dir() and any(p.glob("*.onnx"))), model)]
        got = []
        for one in (False, True):  # hearing runs on two threads; loading is one thread's work
            out, _, peak = Run(cli, one=one).wait(60)
            m = re.search(r"\| [\w.-]+ \| ([\d.]+)% \| (\d+) \| (\d+) \| ([\d.]+) \|", out)
            if not m:
                sys.exit(out[-600:])
            got.append([float(x) for x in m.groups()])
            if HOW == "here":
                got *= 2
                break
        return {"heard_ms": got[0][1], "slowest_ms": got[0][2], "load_ms": got[1][3] * 1000, "wrong_pct": got[0][0], "peak_mb": peak}
    return go


def speak(model):
    def go(tmp):
        folder = model if model == "windows" else next(p for p in (MODELS / model).iterdir() if p.is_dir())
        out, _, peak = Run([REL / "sc-voice-cli.exe", "tts", folder, Path(tmp) / "o.wav", "Done, it is open."], one=True).wait(60)
        unit = {"ms": 1, "s": 1000, "µs": 0.001}
        t = [float(a) * unit[b] for a, b in re.findall(r"(?:in) ([\d.]+)(ms|s|µs)", out)]
        if len(t) < 4:
            sys.exit(out[-600:])
        return {"first_sound_cold_ms": t[0] + t[1], "load_ms": t[0], "warm_ms": t[2], "peak_mb": peak}
    return go


def parse(tmp):
    out, _, peak = Run([REL / "examples/weak.exe", "parse", ROOT / "checks/orders200.txt"], one=True).wait()
    print("   ", out.strip())
    return {**nums(out.split("(")[0]), "peak_mb": peak}


def hands(tmp):
    d = tempfile.mkdtemp(dir=tmp)
    out, _, peak = Run([REL / "examples/weak.exe", "hands", REL / "sc-hands.exe", REL / "testwin.exe", d], {"SC_HANDS_DATA": d}).wait(120)
    if "start_ms" not in out:
        sys.exit(out[-600:])
    return {**nums(out), "peak_mb": peak}


def spin(tmp):
    """Calibration: the same one-thread work, so the cap can be checked."""
    out, _, _ = Run([sys.executable, "-I", "-c", "import time;t=time.perf_counter();x=0\nfor i in range(15000000): x+=i\nprint('spin_ms',(time.perf_counter()-t)*1000)"], one=True).wait()
    return nums(out)


ALL = {"spin": spin, "parse": parse, "hands": hands, "moonshine": hear(MODELS / "moonshine-tiny-int8"),
       "moonshine-base": hear(MORE / "moonshine-base-int8"), "parakeet": hear(MORE / "parakeet-tdt-0.6b-v3-int8"),
       "piper": speak("piper-lessac-medium"), "kokoro": speak("kokoro-multi-lang-v1_1"), "windows": speak("windows"), "app-piper": app("piper-lessac-medium"), "app-windows": app("windows-voices")}

if __name__ == "__main__":
    import psutil
    tmp = tempfile.mkdtemp(prefix="sc-weak-")
    for name in ALL if PARTS == "all" else PARTS.split(","):
        got = []
        for _ in range(ROUNDS):
            busy = psutil.cpu_percent(1)
            got.append({**ALL[name](tmp), "pc_busy_before": busy})
        mid = {x: round(statistics.median(g.get(x) or 0 for g in got), 1) for x in got[0]}
        print(HOW, name, json.dumps(mid), "| each:", [round(next(iter(g.values())) or 0, 1) for g in got], flush=True)
    shutil.rmtree(tmp, ignore_errors=True)
