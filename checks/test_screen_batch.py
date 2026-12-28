"""py -3.14 -I checks/test_screen_batch.py: no screen, no real keys."""
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import screen_batch as b  # noqa: E402

log = Path(tempfile.gettempdir()) / "sc-batch-test.txt"
SLEEP = f'"{sys.executable}" -I -c "import time; time.sleep({{}})"'


def go(cmd, real=lambda: 0.0, limit=1.0):
    t = time.time()
    return b.run("plain", cmd, log, limit, real, 0.05), time.time() - t


assert go(SLEEP.format(0))[0] == "pass"
assert go(f'"{sys.executable}" -I -c "import sys; sys.exit(3)"')[0] == "FAIL 3"
assert go(SLEEP.format(30), limit=0.02)[0] == "time"

# The person is back and stays: ended within a moment after GRACE.
result, took = go(SLEEP.format(30), real=time.time)
assert result == "person" and b.GRACE <= took < b.GRACE + 3, (result, took)

# One bump of the mouse does not end a step.
bump = time.time() + 0.3
result, took = go(SLEEP.format(2), real=lambda: bump if time.time() > bump else 0.0)
assert result == "pass", (result, took)

# What the step started ends with it.
child = f'"{sys.executable}" -I -c "import subprocess,sys; subprocess.run([sys.executable, \'-I\', \'-c\', \'import time; time.sleep(41.5)\'])"'
assert go(child, limit=0.03)[0] == "time"
time.sleep(0.5)
import subprocess  # noqa: E402

left = subprocess.run(["powershell", "-NoProfile", "-Command", "@(Get-CimInstance Win32_Process -Filter \"Name like 'py%'\" | "
                       "Where-Object CommandLine -match 'sleep\\(41\\.5\\)').Count"], capture_output=True, text=True).stdout.strip()
assert left == "0", left

rows = list(b.steps(Path(__file__).with_name("screen_batch.txt")))
assert rows and all(k in ("--turn", "--turn-app", "plain") and 0 < m <= 45 for _, k, m, _ in rows)
assert len({n for n, *_ in rows}) == len(rows), "each name once"
print("ok")
