"""Hearing and speaking models, side by side: peak memory of the whole process tree (whisper-server too),
word errors and time from end of speech to text. Plays no sound and touches no window.
python checks/voice_bench.py <sc-voice-cli.exe> <hearing models dir> <clips dir> <speaking voices dir>"""
import re, subprocess, sys, threading, time
from pathlib import Path

import psutil

CLI, HEAR, CLIPS, SPEAK = (Path(a) for a in sys.argv[1:5])
HEARING = ["moonshine-tiny-int8", "parakeet-tdt-0.6b-v3-int8", "sensevoice-small-int8", "whisper-base.en", "whisper-large-v3-turbo-q5_0"]
VOICES = ["kokoro-multi-lang-v1_1", "vits-piper-en_US-lessac-high", "vits-piper-en_US-lessac-medium", "windows"]
TEXT = "Done. I opened Notepad and typed your note, then saved it in Documents."


def measured(args):
    """Runs the CLI; returns (stdout, stderr, peak private MB, peak working set MB) over it and its children."""
    p = subprocess.Popen([CLI, *args], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, encoding="utf-8")
    peak = [0.0, 0.0]

    def watch():
        while p.poll() is None:
            try:
                procs = [psutil.Process(p.pid), *psutil.Process(p.pid).children(recursive=True)]
                mem = [m.memory_info() for m in procs if m.is_running()]
                peak[0] = max(peak[0], sum(m.private for m in mem) / 2**20)
                peak[1] = max(peak[1], sum(m.rss for m in mem) / 2**20)
            except psutil.Error:
                pass
            time.sleep(0.05)

    t = threading.Thread(target=watch)
    t.start()
    out, err = p.communicate()
    t.join()
    return out, err, *peak


print("| Hearing model | Word errors (20 clean + 5 noisy) | Noisy only | Median ms | p90 ms | Load s | Disk MB | Peak private MB | Peak working set MB |")
print("|---|---|---|---|---|---|---|---|---|")
for id in [a[5:] for a in sys.argv[5:] if a.startswith("hear=")] or HEARING:
    d = HEAR / id
    d = next((s for s in d.iterdir() if (s / "tokens.txt").exists()), d)  # archives unpack one folder down
    out, err, priv, ws = measured(["bench", str(CLIPS), id, str(d)])
    row = out.strip().splitlines()[-1] if out.strip() else ""
    if not row.startswith("|"):
        print(f"| {id} | failed: {err.strip()[-200:]} |")
        continue
    cells = [c.strip() for c in row.strip("|").split("|")]  # id, wer, med, p90, load, mb
    # Noisy clips alone, from the per-clip lines.
    ref = dict(line.split("\t", 1) for line in (CLIPS / "sentences.tsv").read_text(encoding="utf-8").splitlines())
    clips = [line.split("\t") for line in err.splitlines() if line.startswith("clip\t")]
    noisy = [(ref[Path(c[1]).name], c[3] if len(c) > 3 else "") for c in clips if "noise" in c[1]]

    def words(s):
        return [w for w in re.sub(r"[^a-z0-9 ]", "", s.lower().replace("-", " ").replace("'", " ")).split()]

    def dist(a, b):
        d = list(range(len(b) + 1))
        for i, x in enumerate(a):
            prev, d[0] = d[0], i + 1
            for j, y in enumerate(b):
                prev, d[j + 1] = d[j + 1], min(prev + (x != y), d[j] + 1, d[j + 1] + 1)
        return d[len(b)]

    ne = sum(dist(words(r), words(h)) for r, h in noisy)
    nt = sum(len(words(r)) for r, _ in noisy) or 1
    print(f"| {id} | {cells[1]} | {100 * ne / nt:.1f}% | {cells[2]} | {cells[3]} | {cells[4]} | {cells[5]} | {priv:.0f} | {ws:.0f} |", flush=True)

print("\n| Speaking voice | Load s | First sentence, cold ms | Next sentences ms | Peak private MB | Peak working set MB |")
print("|---|---|---|---|---|---|")
for v in VOICES:
    engine = "windows" if v == "windows" else str(SPEAK / v)
    out, err, priv, ws = measured(["tts", engine, str(Path(__import__("tempfile").gettempdir()) / "sc-voice-bench.wav"), TEXT])
    load = re.search(r"loaded in ([\d.]+)(ms|s|µs)", out)
    made = re.findall(r"made in ([\d.]+)(ms|s|µs)", out)
    ms = lambda m: float(m[0]) * {"ms": 1, "s": 1000, "µs": 0.001}[m[1]]  # noqa: E731
    if not load or not made:
        print(f"| {v} | failed: {(err or out).strip()[-200:]} |")
        continue
    load = load.groups()
    print(f"| {v} | {ms(load) / 1000:.1f} | {ms(load) + ms(made[0]):.0f} | {ms(made[-1]):.0f} | {priv:.0f} | {ws:.0f} |", flush=True)
