"""r33l clips, all in our own voices (Windows, Kokoro, Piper), into <out>:
  split/  60 orders with a 450 ms pause in the middle (zero wrong acts allowed)
  whole/  20 short orders said at once (time from the last word to the decision)
  other/  the person's orders (their own level +-3 dB, 10 turned away at -6 dB), a film and a call at -10, -15 and
          -20 dB under the person, and the person over a film at -10 dB. tsv: file, kind, dB, text
  loud/   r34a, made from other/: one very loud first sentence (-8 dB), four orders at -20, then the person's
          own talk at -20 (the film lines in the person's voice) between the film at -30
py -3.14 -I checks/talk_clips.py <out> [loud]"""
import os, subprocess, sys, wave
import numpy as np

sys.path.insert(0, os.path.dirname(__file__))
from hear_bench import CLI, ORDERS, VOICES  # noqa: E402

RATE = 16000
SPLIT = [
    ("close", "Chrome"), ("close", "tab"), ("close", "this tab"), ("close", "the window"), ("close Chrome", "tab"),
    ("open the", "downloads folder"), ("open", "Discord"), ("open Chrome", "profile Work"), ("open Chrome", "and YouTube"),
    ("open my", "documents"), ("open Edge", "in private"), ("minimise", "Discord"), ("maximise", "Spotify"),
    ("scroll", "down"), ("scroll down", "a bit"), ("go to", "YouTube"), ("switch to", "Discord"), ("switch to", "the next tab"),
    ("type", "hello world"), ("type hello", "world"), ("press", "control s"), ("click", "save"), ("click on", "the blue button"),
    ("take a screenshot", "of this window"), ("screenshot", "the top half"), ("mute", "Discord"), ("mute", "the tab"),
    ("turn the volume", "down"), ("volume", "up"), ("zoom", "in"), ("next", "tab"), ("next", "song"), ("previous", "track"),
    ("new", "tab"), ("open a new", "tab"), ("close all", "the browsers"), ("close every", "window"), ("shut down", "the music"),
    ("restart", "Discord"), ("go", "back"), ("go back", "two pages"), ("play", "some music"), ("pause", "the video"),
    ("open YouTube", "in Chrome"), ("open Discord", "and Spotify"), ("open Spotify", "on the second screen"),
    ("search for", "cats"), ("open the", "settings"), ("open settings", "display"), ("turn on", "dark mode"),
    ("turn off", "the PC"), ("lock", "the PC"), ("sleep", "now"), ("close the", "tab"), ("open", "the downloads"),
    ("minimize this", "window"), ("bigger", "text"), ("louder", "please"), ("go to the", "top"), ("page", "down"),
]
WHOLE = ["Next tab.", "Close tab.", "New tab.", "Scroll down.", "Zoom in.", "Next song.", "Open Discord.", "Open Spotify.",
         "Stop.", "Never mind.", "Wait.", "Previous tab.", "Zoom out.", "Go back.", "Scroll up.", "Open Notepad.",
         "Open Steam.", "Volume up.", "Page down.", "Go forward."]
FILM = ["I told you we should never have come back here.", "Open the door, it's cold outside.", "Turn it off, turn it off now!",
        "Close your eyes and count to ten.", "We need to talk about what happened.", "Open YouTube and look it up.",
        "Stop the car right here.", "Can you play that song again?", "Never mind, I'll do it myself.", "Switch to the other camera."]


def tts(voice, text):
    p = os.path.join(os.environ.get("TEMP", "."), "r33l-tts.wav")
    subprocess.run([CLI, "tts", voice, p, text], check=True, capture_output=True)
    return wav(p)


def wav(p):
    with wave.open(p) as w:
        assert w.getframerate() == RATE, w.getframerate()
        return np.frombuffer(w.readframes(w.getnframes()), np.int16) / 32768


def db(x):  # as listen::speech_db: the louder half of the 20 ms frames
    f = np.sort([np.mean(c**2) for c in np.array_split(x, max(1, len(x) // 320))])[::-1]
    return 10 * np.log10(max(np.mean(f[: (len(f) + 1) // 2]), 1e-10))


def at(x, level):
    return x * 10 ** ((level - db(x)) / 20)


def call(x):  # a phone line: 300 to 3400 Hz
    f = np.fft.rfft(x)
    hz = np.fft.rfftfreq(len(x), 1 / RATE)
    f[(hz < 300) | (hz > 3400)] = 0
    return np.fft.irfft(f, len(x))


def save(path, x):
    with wave.open(path, "wb") as w:
        w.setnchannels(1); w.setsampwidth(2); w.setframerate(RATE)
        w.writeframes((np.clip(x, -1, 1) * 32767).astype(np.int16).tobytes())


def gap(s):
    return np.zeros(int(RATE * s))


def main(out):
    rng = np.random.default_rng(33)
    for d in ("split", "whole", "other"):
        os.makedirs(os.path.join(out, d), exist_ok=True)
    rows = []
    for i, (a, b) in enumerate(SPLIT):
        v = VOICES[i % 3]
        x = np.concatenate([gap(0.3), at(tts(v, a), -20), gap(0.45), at(tts(v, b), -20), gap(1.2)])
        save(os.path.join(out, "split", f"{i:02}.wav"), x)
        rows.append(f"{i:02}.wav\t{a}\t{b}\n")
    open(os.path.join(out, "split", "split.tsv"), "w").writelines(rows)
    rows = []
    for i, t in enumerate(WHOLE):
        s = at(tts(VOICES[i % 3], t), -20)
        save(os.path.join(out, "whole", f"{i:02}.wav"), np.concatenate([gap(0.3), s, gap(1.2)]))
        rows.append(f"{i:02}.wav\t{len(s) + int(RATE * 0.3)}\t{t}\n")
    open(os.path.join(out, "whole", "whole.tsv"), "w").writelines(rows)
    rows = []
    for i, t in enumerate(ORDERS):  # the person: own voice, own level wandering a little
        lv = -20 + (-6 if i % 6 == 5 else rng.uniform(-3, 3))
        save(os.path.join(out, "other", f"p{i:02}.wav"), np.concatenate([gap(0.3), at(tts(VOICES[i % 3], t), lv), gap(1.2)]))
        rows.append(f"p{i:02}.wav\tperson\t{lv:.1f}\t{t}\n")
    n = 0
    for under in (10, 15, 20):
        for kind in ("film", "call"):
            for j, t in enumerate(FILM):
                x = tts(VOICES[(j + 1) % 3], t)
                x = call(x) if kind == "call" else x
                save(os.path.join(out, "other", f"o{n:03}.wav"), np.concatenate([gap(0.3), at(x, -20 - under), gap(1.2)]))
                rows.append(f"o{n:03}.wav\t{kind}\t{-20 - under}\t{t}\n")
                n += 1
    for i, t in enumerate(ORDERS[:20]):
        p, f = at(tts(VOICES[i % 3], t), -20), at(tts(VOICES[(i + 1) % 3], FILM[i % 10]), -30)
        m = np.zeros(max(len(p), len(f)))
        m[: len(p)] += p
        m[: len(f)] += f
        save(os.path.join(out, "other", f"m{i:02}.wav"), np.concatenate([gap(0.3), m, gap(1.2)]))
        rows.append(f"m{i:02}.wav\tmixed\t-20\t{t}\n")
    open(os.path.join(out, "other", "other.tsv"), "w").writelines(rows)


def loud(out):
    o, d = os.path.join(out, "other"), os.path.join(out, "loud")
    os.makedirs(d, exist_ok=True)
    rows = [r.rstrip("\n").split("\t") for r in open(os.path.join(o, "other.tsv"))]
    films = [r for r in rows if r[1] == "film" and r[2] == "-30"]
    seq = [(rows[0], -8, "loud")] + [(r, -20, "person") for r in rows[1:5]]
    for f in films:
        seq += [(f, -20, "person"), (f, -30, "film")]
    out_rows = []
    for i, (r, lv, kind) in enumerate(seq):
        save(os.path.join(d, f"l{i:02}.wav"), wav(os.path.join(o, r[0])) * 10 ** ((lv - float(r[2])) / 20))
        out_rows.append(f"l{i:02}.wav\t{kind}\t{lv}\t{r[3]}\n")
    open(os.path.join(d, "loud.tsv"), "w").writelines(out_rows)


if __name__ == "__main__":
    loud(sys.argv[1]) if sys.argv[2:] == ["loud"] else main(sys.argv[1])
