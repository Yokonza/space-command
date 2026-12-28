"""Every test that needs the real screen, in one go, while nobody uses the PC.

py -3.14 -I checks/screen_batch.py [--list FILE] [--only WORD] [--again]

Reads checks/screen_batch.txt: `name | --turn or --turn-app | most minutes | command`, one step per line, # for notes.
Starts a step only after 60 s without a real key or mouse event. When the person comes back in the middle, the step is
ended at once, held keys are let go, and the same step starts again when the PC is quiet; so keep steps short.
What passed is kept in D:/build/logs/batch/state.json with its commit: a second start does only the rest (--again: all).
"""
import argparse
import ctypes
import json
import os
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import agents  # noqa: E402

LOGS = Path("D:/build/logs/batch")
GRACE = 1.5  # seconds of real input before a step is ended: a bumped mouse gives a single short burst
TRIES = 6


def steps(path):
    for line in Path(path).read_text(encoding="utf-8").splitlines():
        if line.strip() and not line.startswith("#"):
            name, kind, minutes, cmd = (x.strip() for x in line.split("|", 3))
            yield name, kind, float(minutes), cmd


def let_go():
    """Keys and buttons a test held when it was ended. Only those that are down now."""
    u = ctypes.WinDLL("user32")
    for vk in (0x10, 0x11, 0x12, 0x5B, 0x5C, 0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5):
        if u.GetAsyncKeyState(vk) & 0x8000:
            u.keybd_event(vk, 0, 2, 0)
    for vk, up in ((1, 4), (2, 0x10)):
        if u.GetAsyncKeyState(vk) & 0x8000:
            u.mouse_event(up, 0, 0, 0, 0)


def screen_on(keep=True):
    """Our browsers draw nothing while the screen is off (22 Dec: 16 tests failed so). On, and kept on until we end;
    not kept for the step that puts it off itself."""
    ctypes.windll.kernel32.SetThreadExecutionState(0x80000003 if keep else 0x80000000)
    u = ctypes.WinDLL("user32")
    u.mouse_event(1, 1, 0, 0, 0)
    u.mouse_event(1, -1 & 0xFFFFFFFF, 0, 0, 0)
    time.sleep(1.5)


def run(kind, cmd, log, limit, real=lambda: agents._last_real[0], pause=0.1):
    """'pass', 'FAIL n', 'time' or 'person' (somebody touched the PC, so it was ended)."""
    env = {**os.environ, "SC_BATCH": "1", "PYTHONUTF8": "1"}
    full = cmd if kind == "plain" else f'py -3.14 -I checks/agents.py {kind} {cmd}'
    first = None
    with open(log, "wb") as f:
        began = time.time()
        p = subprocess.Popen(full, stdout=f, stderr=subprocess.STDOUT, env=env, creationflags=subprocess.CREATE_NEW_PROCESS_GROUP)
        p.job = agents.job(p)
        while p.poll() is None:
            now, touched = time.time(), real()
            if touched > began:
                first = first or touched
                if touched - first >= GRACE:
                    return stop(p, "person")
                if now - touched > 5:
                    first = None  # a single bump, long past
                    began = now
            if now - began > limit * 60:
                return stop(p, "time")
            time.sleep(pause)
    return "pass" if p.returncode == 0 else f"FAIL {p.returncode}"


def stop(p, why):
    # Our own child and what it started, by its job: never `taskkill /t`, which follows reused parent numbers (r35e).
    agents.end_job(p.job, p)
    let_go()
    return why


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    a = argparse.ArgumentParser()
    a.add_argument("--list", default=str(Path(__file__).with_suffix(".txt")))
    a.add_argument("--only", default="")
    a.add_argument("--again", action="store_true")
    a = a.parse_args()
    LOGS.mkdir(parents=True, exist_ok=True)
    commit = subprocess.run(["git", "rev-parse", "--short", "HEAD"], capture_output=True, text=True).stdout.strip()
    state = LOGS / "state.json"
    done = {} if a.again or not state.exists() else json.loads(state.read_text())
    bad = 0
    for name, kind, minutes, cmd in steps(a.list):
        if a.only not in name or done.get(name) == ["pass", commit]:
            continue
        for _ in range(TRIES):
            agents.wait_quiet(60)
            screen_on("screen off" not in name)
            began = time.time()
            result = run(kind, cmd, LOGS / f"{name.replace(' ', '-')}.txt", minutes)
            print(f"{time.strftime('%H:%M')} {result:8} {name} ({time.time() - began:.0f} s)", flush=True)
            if result != "person":
                break
        bad += result != "pass"
        done[name] = [result, commit]
        state.write_text(json.dumps(done, indent=1))
    print(f"END: {bad} not passed", flush=True)
    sys.exit(bad > 0)


if __name__ == "__main__":
    main()
