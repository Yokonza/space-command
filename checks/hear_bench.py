"""Hearing bench: 60 PC orders in our own voices (20 with noise), then `sc-voice-cli bench` per model.
  py -3.14 -I checks/hear_bench.py make <clips dir>
  py -3.14 -I checks/hear_bench.py run <clips dir> <id> <model dir> [max clips]
Names = capitalized words after the first; name % = name words missing from what was heard."""
import os, re, subprocess, sys, time, wave
import numpy as np, psutil

CLI = "f:/sc-voice-target/x86_64-pc-windows-gnullvm/release/sc-voice-cli.exe"
M = os.path.expandvars("%LOCALAPPDATA%/SpaceCommand/models/")
VOICES = ["windows", M + "kokoro-multi-lang-v1_1/kokoro-multi-lang-v1_1", M + "piper-lessac-medium/vits-piper-en_US-lessac-medium"]
ORDERS = """Open YouTube|Open Discord|Close Discord|Close this tab|Open Chrome profile Work|Close all the browsers
Open After Effects|Open Instagram|Turn the volume down|Open Codex|Open Claude|Take a screenshot
Open the downloads folder|Mute the sound|Open Notepad and type hello|Switch to Spotify|Minimize everything
Open Photoshop|Open Visual Studio Code|Open Firefox|Close Microsoft Edge|Open Outlook and check my mail
Open Telegram|Open WhatsApp|Play the next song on Spotify|Open Steam|Close Steam|Open Netflix
Open Gmail in a new tab|Search Google for pizza near me|Open Excel|Open Word|Open PowerPoint
Open Slack|Open Zoom|Open Teams|Open Figma|Open GitHub|Open Reddit|Open Twitter|Open TikTok
Open Amazon|Open Wikipedia|Open the Calculator|Open File Explorer|Open Task Manager|Open Blender
Open OBS Studio|Open Premiere Pro|Open Obsidian|Open Notion|Open ChatGPT|Switch to Chrome
Close Spotify|Open the Settings app|Turn the volume up|Open Twitch|Open LinkedIn|Open Paint|Open VLC"""
ORDERS = [s.strip() for s in ORDERS.replace("\n", "|").split("|")]
assert len(ORDERS) == 60, len(ORDERS)
NOISY = set(range(40, 60))


def norm(s):
    return [w for w in re.sub(r"[^a-z0-9 ]", "", s.lower().replace("-", " ").replace("'", " ")).split()]


def make(out):
    os.makedirs(out, exist_ok=True)
    rng = np.random.default_rng(7)
    lines = []
    for i, text in enumerate(ORDERS):
        f = f"{i:02}-{'noisy' if i in NOISY else 'clean'}-v{i % 3}.wav"
        p = os.path.join(out, f)
        subprocess.run([CLI, "tts", VOICES[i % 3], p, text], check=True, capture_output=True)
        if i in NOISY:
            with wave.open(p) as w:
                rate, x = w.getframerate(), np.frombuffer(w.readframes(w.getnframes()), np.int16) / 32768
            t = np.arange(len(x)) / rate
            hum = sum(np.sin(2 * np.pi * h * 120 * t + rng.uniform(0, 6)) / h for h in (1, 2, 3))  # fan-like
            n = rng.normal(0, 1, len(x)) + 3 * hum
            n *= np.sqrt(np.mean(x**2) / np.mean(n**2) / 10 ** (15 / 10))  # 15 dB SNR
            with wave.open(p, "wb") as w:
                w.setnchannels(1); w.setsampwidth(2); w.setframerate(rate)
                w.writeframes((np.clip(x + n, -1, 1) * 32767).astype(np.int16).tobytes())
        lines.append(f"{f}\t{text}\n")
    open(os.path.join(out, "sentences.tsv"), "w").writelines(lines)


def run(clips, id, model, limit=60):
    rows = open(os.path.join(clips, "sentences.tsv")).readlines()
    if int(limit) < 60:  # an evenly spread subset
        sub = os.path.join(clips, f"sub{limit}")
        os.makedirs(sub, exist_ok=True)
        rows = rows[:: 60 // int(limit)]
        open(os.path.join(sub, "sentences.tsv"), "w").writelines(f"../{r}" for r in rows)
        clips = sub
    p = psutil.Popen([CLI, "bench", clips, id, model], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    peak = 0
    while p.poll() is None:
        try:
            peak = max(peak, sum(q.memory_info().private for q in [p, *p.children(recursive=True)]))
        except psutil.Error:
            pass
        time.sleep(0.05)
    out, err = p.communicate()
    ref = {os.path.basename(r.split("\t")[0]): r.split("\t")[1].strip() for r in rows}
    noisy = [0, 0]; names = [0, 0]
    for l in err.splitlines():
        if not l.startswith("clip\t"):
            continue
        _, f, _, heard = (l.split("\t") + [""])[:4]
        f = os.path.basename(f); r = ref[f]; h = norm(heard)
        for w in r.split()[1:]:
            if w[0].isupper():
                for n in norm(w):
                    names[0] += n not in h; names[1] += 1
        if "noisy" in f:
            noisy[0] += wer(norm(r), h); noisy[1] += len(norm(r))
    print(out.strip(), f"noisy {100 * noisy[0] / max(noisy[1], 1):.1f}% | names {100 * names[0] / names[1]:.1f}% | peak {peak / 1e6:.0f} MB")
    print("\n".join(l for l in err.splitlines() if l.startswith("  worst")))


def wer(r, h):
    d = list(range(len(h) + 1))
    for i, rw in enumerate(r):
        prev, d[0] = d[0], i + 1
        for j, hw in enumerate(h):
            prev, d[j + 1] = d[j + 1], min(prev + (rw != hw), d[j] + 1, d[j + 1] + 1)
    return d[len(h)]


if __name__ == "__main__":
    {"make": make, "run": run}[sys.argv[1]](*sys.argv[2:])
