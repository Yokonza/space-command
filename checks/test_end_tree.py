"""python -I checks/test_end_tree.py: a reused parent number is no parent; a real tree of ours ends whole."""
import subprocess, sys, time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from end_tree import born, end_tree, parents, tree  # noqa: E402

# 10 is ours and new. 20 is its child. 30 (the person's) was started long ago by an older program that also had number 10.
start = {10: 500, 20: 600, 21: 700, 30: 100, 31: 650}
assert tree(10, {10: 1, 20: 10, 21: 20, 30: 10, 31: 30}, start.get) == [10, 20, 21]
p = subprocess.Popen([sys.executable, "-I", "-c", "import subprocess,time;subprocess.Popen(['ping','-n','60','127.0.0.1'],stdout=-3);time.sleep(60)"])
for _ in range(100):
    all_ = tree(p.pid, parents(), born)
    if len(all_) > 1:
        break
    time.sleep(0.05)
assert len(all_) > 1, "the child did not start"
end_tree(p.pid)
time.sleep(0.5)
assert p.poll() is not None and not [x for x in all_ if born(x) and x in parents()], "something of ours still runs"
print("ok")
