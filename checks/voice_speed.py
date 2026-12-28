"""End of speech to first sound, through the app's own talk path (`space-command --run --talk`), 20 turns per brain.
python -I checks/voice_speed.py <folder with space-command.exe and sc-voice-cli.exe> <turns> brain [brain ...]
brain: "ollama:qwen3.5:4b" (127.0.0.1:11500) or "claude-code:haiku". Plays replies aloud at volume 0.4, one run at a
time in the screen turn (agents.py's lock). Prints a table: median and p90 of hearing, first words, first sound."""
import importlib.util, json, os, re, statistics, subprocess, sys, tempfile
from pathlib import Path

spec = importlib.util.spec_from_file_location("agents", Path(__file__).with_name("agents.py"))
agents = importlib.util.module_from_spec(spec)
spec.loader.exec_module(agents)

# The first-run voice, in the app's own download layout (<models>/<id>/): a hand-made folder named otherwise is not
# found, and the app then speaks with whatever else is there (Kokoro, 2 s slower; seen 19 Dec).
MODELS, HEAR, SPEAK = "E:/sc-docs-models/app", "moonshine-tiny-int8", "piper-lessac-medium"
QUESTIONS = ["What is the capital of France?", "How many days are in a leap year?", "What is twelve times eight?",
             "Give me one tip for sleeping better.", "What colour do you get from blue and yellow?"]


def p90(v):
    v = sorted(v)
    return v[min(len(v) - 1, round(0.9 * (len(v) - 1)))]


def turn(exe, brain, wav, tmp):
    app = tmp / "app"
    app.mkdir(exist_ok=True)
    (app / "vault").mkdir(exist_ok=True)
    (app / "settings.json").write_text(json.dumps({
        "first_run": False, "models_dir": MODELS, "roles": {"brain": brain, "hear": HEAR, "speak": SPEAK},
        "downloads": {id: {"done": 1, "total": 1, "status": "ready"} for id in (HEAR, SPEAK)}, "fields": {"ollama": {"server": "http://127.0.0.1:11500"}},
        "connections": {brain.split(":")[0]: {"status": "connected", "message": ""}},
        "settings": {"control": {"mode": "ask", "trust": "serious", "takeover": False, "blocked": [], "max_steps": 25},
                     "voice": {"mic": None, "mode": "hold", "language": "en", "speak_replies": True, "speed": 1,
                               "volume": 0.4, "terms": []},
                     "memory": {"vault": str(app / "vault")}}}))
    env = {**os.environ, "SC_APP_DATA": str(app), "SC_HANDS_DATA": str(tmp / "hands"), "SC_VOICE_FILE": str(wav)}
    for _ in range(100):
        if not os.environ.get("SC_SCREEN_TURN"):  # inside --turn the lock is already ours
            agents.wait_turn()
        p = subprocess.run([exe / "space-command.exe", "--run", "--talk"], env=env, capture_output=True, text=True,
                           encoding="utf-8", timeout=240)
        if "already running" not in p.stdout + p.stderr:
            break
    ev = [json.loads(l) for l in p.stdout.splitlines() if l.startswith("{")]
    heard = next((e["ms"] for e in ev if e["event"] == "heard" and e["payload"].get("final")), None)
    words = next((e["ms"] for e in ev if e["event"] == "reply" and e["payload"].get("text", "").strip()), None)
    sound = re.search(r"first sound at the speakers: (\d+) ms", p.stdout)
    if not sound or os.environ.get("SC_SPEED_DEBUG"):
        print("\n".join(l[:160] for l in (p.stdout + p.stderr).splitlines() if "speak_level" not in l)[-3000:], file=sys.stderr)
    said = next((e["payload"]["text"][:60] for e in reversed(ev) if e["event"] == "reply"), "")
    return heard, words, int(sound.group(1)) if sound else None, said


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    exe, turns, brains = Path(sys.argv[1]), int(sys.argv[2]), sys.argv[3:]
    with tempfile.TemporaryDirectory(prefix="sc-speed-", ignore_cleanup_errors=True) as tmp:
        tmp = Path(tmp)
        wavs = []
        for i, q in enumerate(QUESTIONS):
            w = tmp / f"q{i}.wav"
            subprocess.run([exe / "sc-voice-cli.exe", "tts", "windows", str(w), q], check=True, capture_output=True)
            wavs.append(w)
        print("| Brain | Turns with sound | Hearing ms | First words ms | First sound ms (median / p90) |\n|---|---|---|---|---|")
        for brain in brains:
            rows = []
            for i in range(turns):
                r = turn(exe, brain, wavs[i % len(wavs)], tmp)
                print("  ", brain, i, r, file=sys.stderr, flush=True)
                rows.append(r)
            ok = [r for r in rows if None not in r[:3]]
            if not ok:
                print(f"| {brain} | 0/{turns} | | | |")
                continue
            col = lambda k: f"{statistics.median(r[k] for r in ok):.0f} / {p90([r[k] for r in ok]):.0f}"
            print(f"| {brain} | {len(ok)}/{turns} | {col(0)} | {col(1)} | {col(2)} |", flush=True)


if __name__ == "__main__":
    main()
