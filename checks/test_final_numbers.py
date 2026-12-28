import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from final_numbers import fill  # noqa: E402


def test_fills_known_and_names_the_missing():
    with tempfile.TemporaryDirectory() as d:
        f = Path(d) / "a.md"
        f.write_text("size {{FINAL:installer_size}}, tests {{FINAL:tests_rust}}", encoding="utf-8")
        done, left = fill([f], {"installer_size": "21 MB"})
        assert left == [f"{f}: tests_rust"]
        done, left = fill([f], {"installer_size": "21 MB", "tests_rust": 900})
        assert left == [] and done[f] == "size 21 MB, tests 900"


if __name__ == "__main__":
    test_fills_known_and_names_the_missing()
    print("ok")
