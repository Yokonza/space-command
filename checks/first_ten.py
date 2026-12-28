"""The person's first ten minutes with the release build (r32g): first start, setup skipped, a fake local Ollama
connected, the tick, one question answered, a setting by words, a reminder in one minute that really comes, quit,
start again: everything still there. Our own data folders only; pictures are of our own pages (WebView2 debug port).
python -I checks/agents.py --turn-app python -I checks/first_ten.py <space-command.exe> <shots dir>"""
import json, os, shutil, subprocess, sys, tempfile, threading, time, urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

import psutil

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from theirs import shut_out  # noqa: E402

ROOT, PORT = Path(__file__).resolve().parent.parent, 9383
EXE, SHOTS = Path(sys.argv[1]), Path(sys.argv[2])
MODELS = {"qwen3.5:9b": ["completion", "tools", "vision"], "tiny:1b": ["completion"]}


class FakeOllama(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def send(self, body, stream=False):
        self.send_response(200)
        self.send_header("Content-Type", "application/x-ndjson" if stream else "application/json")
        self.end_headers()
        self.wfile.write(body.encode())

    def do_GET(self):
        if self.path == "/api/tags":
            self.send(json.dumps({"models": [{"name": n, "size": 6_600_000_000} for n in MODELS]}))
        elif self.path == "/api/ps":
            self.send(json.dumps({"models": [{"name": "qwen3.5:9b", "model": "qwen3.5:9b"}]}))
        else:
            self.send(json.dumps({"version": "0.13.0"}))

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers.get("Content-Length", 0))) or b"{}")
        if self.path == "/api/show":
            self.send(json.dumps({"capabilities": MODELS.get(body.get("model"), ["completion"])}))
        elif self.path == "/api/chat":
            words = "Two plus two is four."
            self.send(json.dumps({"message": {"role": "assistant", "content": words}, "done": True, "eval_count": 6}) + "\n", stream=True)
        else:
            self.send(json.dumps({"done": True}))


def ui(step, arg=None):
    p = subprocess.run(["node", ROOT / "checks/first_ten.mjs", str(PORT), step, str(SHOTS), *([arg] if arg else [])], capture_output=True, text=True, encoding="utf-8", timeout=300)
    try:
        out = json.loads(p.stdout.strip().splitlines()[-1])
    except (IndexError, json.JSONDecodeError):
        out = {"fail": (p.stderr or p.stdout)[-300:]}
    print(f"{step}: {json.dumps(out)[:900]}", flush=True)
    return out


def start(data):
    shut_out(data / "app" / "settings.json")
    env = {**os.environ, "SC_APP_DATA": str(data / "app"), "SC_HANDS_DATA": str(data / "hands"), "WEBVIEW2_USER_DATA_FOLDER": str(data / "web"), "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS": f"--remote-debugging-port={PORT}"}
    return subprocess.Popen([str(EXE)], env=env, cwd=str(data))


def copies():
    """Every running copy of the app. Names come with the list: a process that ends meanwhile is no error."""
    return [q for q in psutil.process_iter(["name", "exe"]) if (q.info["name"] or "").lower() == "space-command.exe"]


def up(data):
    """Starts the app and waits for its pages. Another copy of the app (another AI's) takes our start over and ours
    ends at once, so that is said and tried again, three times."""
    for n in range(3):
        for waited in range(240):  # one app per person: another copy (another AI's) takes our start over
            others = copies()
            if not others:
                break
            if waited == 0:
                print(f"waiting for other app copies to end: {[q.info['exe'] for q in others]}", flush=True)
            time.sleep(5)
        p = start(data)
        for _ in range(60):
            if p.poll() is not None:
                break
            try:
                urllib.request.urlopen(f"http://127.0.0.1:{PORT}/json/version", timeout=1)
                time.sleep(4)
                return p
            except OSError:
                time.sleep(0.5)
        others = [f"{q.pid} {q.info['exe']}" for q in copies() if q.pid != p.pid]
        print(f"start {n + 1} did not come up (ended: {p.poll()}); other app copies: {others or 'none'}", flush=True)
        ended(p)
        time.sleep(20)
    sys.exit("the app did not come up")


def ended(p, s=10):
    try:
        procs = [psutil.Process(p.pid), *psutil.Process(p.pid).children(recursive=True)]
    except psutil.NoSuchProcess:
        return True
    _, alive = psutil.wait_procs(procs, timeout=s)
    for q in alive:
        q.kill()
    return not alive


def main():
    SHOTS.mkdir(parents=True, exist_ok=True)
    server = ThreadingHTTPServer(("127.0.0.1", 0), FakeOllama)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    base = f"http://127.0.0.1:{server.server_port}"
    data = Path(tempfile.mkdtemp(prefix="r32g-first-"))
    r = {}
    try:
        p = up(data)
        r["skip"] = ui("skip")
        r["connect"] = ui("connect", base)
        r["question"] = ui("ask", "what is two plus two")
        r["by_words"] = ui("ask", "make the text bigger")
        r["remind"] = ui("ask", "remind me in 1 minute to stretch")
        r["reminder"] = ui("reminder", "stretch")
        ui("quit")
        r["quit_ended"] = ended(p)
        print(f"quit: the whole tree ended by itself: {r['quit_ended']}", flush=True)
        p = up(data)
        r["after"] = ui("after")
        ui("quit")
        r["second_quit_ended"] = ended(p)
        print(f"second quit ended by itself: {r['second_quit_ended']}", flush=True)
    finally:
        server.shutdown()
        time.sleep(1)
        shutil.rmtree(data, ignore_errors=True)
    return r


if __name__ == "__main__":
    main()
