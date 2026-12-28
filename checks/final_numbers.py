"""Fill every {{FINAL:<name>}} marker in the texts from one JSON file of the last build's numbers.

Run: python -I checks/final_numbers.py numbers.json   (JSON: {"installer_size": "21.3 MB", ...})
Exits 1, naming file and marker, when a marker has no value. Writes nothing in that case.
"""
import json
import re
import sys
from pathlib import Path

MARK = re.compile(r"\{\{FINAL:([a-z_]+)\}\}")
ROOT = Path(__file__).resolve().parent.parent
TEXTS = ["README.md", "CHANGELOG.md", "docs/*.md", "site/src/pages/*.html", "site/*.html"]


def fill(files, numbers):
    """Returns {path: new text} and the list of markers left without a value."""
    done, left = {}, []
    for f in files:
        text = f.read_text(encoding="utf-8")
        if not MARK.search(text):
            continue
        left += [f"{f}: {n}" for n in MARK.findall(text) if n not in numbers]
        done[f] = MARK.sub(lambda m: str(numbers.get(m[1], m[0])), text)
    return done, left


def main(argv):
    if len(argv) != 2:
        sys.exit(__doc__)
    numbers = json.loads(Path(argv[1]).read_text(encoding="utf-8"))
    files = sorted({p for g in TEXTS for p in ROOT.glob(g)})
    done, left = fill(files, numbers)
    if left:
        print("No value for:\n" + "\n".join(left))
        return 1
    for f, text in done.items():
        f.write_text(text, encoding="utf-8", newline="")
    print(f"Filled {len(done)} files.")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
