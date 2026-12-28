"""Review 11 #17: two --turn-app callers never run at once. A test-only mutex name; no real turn, no window.
python -I checks/test_agents_turn_app.py"""
import subprocess, sys, unittest
from pathlib import Path

HERE = Path(__file__).parent
sys.path.insert(0, str(HERE))
import agents  # noqa: E402

NAME = "Local\\SpaceCommand-test-turn-app-lock"
# Another process tries the lock without waiting: exit 0 if it is busy, 1 if it got it.
TRY = ("import sys; sys.path.insert(0, %r); import agents; h = agents.take(%r, 0); sys.exit(1 if h else 0)" % (str(HERE), NAME))


class TurnApp(unittest.TestCase):
    def test_lock_held_for_whole_command(self):
        agents.wait_turn = lambda *a, **k: True  # no real screen turn
        code = agents.turn_app([sys.executable, "-I", "-c", TRY], lock=NAME)
        self.assertEqual(code, 0, "a second caller got the turn-app lock while the first ran")
        free = subprocess.call([sys.executable, "-I", "-c", TRY])
        self.assertEqual(free, 1, "the lock was not given back after the command")


if __name__ == "__main__":
    unittest.main()
