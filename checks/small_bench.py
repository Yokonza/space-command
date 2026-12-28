"""r35s: the small AI's ways, scored straight against llama-server with the exam harness's rules (brain/tests/r33p_local.rs).
python -I checks/small_bench.py <way> <dev|check> [--port 18092] [--misses]
Ways: b schema, c b + nearest solved examples, d c + checker and one more try, e rewrite into our orders, f c with the
model's own names, g c + majority of three where unsure. Our rules (brain example `hear`) go first, as in the app.
check.txt is scored only: its misses are never printed (--misses works on dev alone)."""
import json, math, re, subprocess, sys, time, urllib.request
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
HEAR = Path(r"E:\sc-rg-target\x86_64-pc-windows-gnullvm\debug\examples\hear.exe")
PROGRAMS = ("Discord|Google Chrome|Microsoft Edge|Adobe After Effects 2026|Codex|Claude|Spotify|Notepad|Paint|Telegram Desktop|"
            "Visual Studio Code|Steam|Calculator|File Explorer|Settings|Task Manager|OBS Studio|Firefox").split("|")
PROFILES = ["Chrome: Light8BB", "Chrome: Work", "Edge: Personal"]
SITES = [l.split(" = ")[0] for l in (ROOT / "core/src/pc/sites.txt").read_text("utf8").splitlines() if " = " in l and not l.startswith("#")]


def squash(s):
    return "".join(c for c in s.lower() if c.isalnum())


class Rules:
    """Our parser and Hands' quick orders, one request per line (brain/examples/hear.rs)."""

    def __init__(self):
        self.p = subprocess.Popen([str(HEAR)], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding="utf8")
        self.memo = {}

    def __call__(self, text):
        text = " ".join(text.split())
        if text not in self.memo:
            self.p.stdin.write(text + "\n")
            self.p.stdin.flush()
            self.memo[text] = json.loads(self.p.stdout.readline())
        return self.memo[text]


RULES = None


# ---- scoring: the harness's `fits`, `score`, `best` ----
def fits(o, want):
    verb, name, private, window = o
    for w in want.split(" ; "):
        w = w.removesuffix(" + AI")
        if w == "desktop" and (verb, name) == ("window", "all"):  # r35p: minimise everything is the desktop
            return True
        v, _, rest = w.partition(" ")
        if (v, verb) in [("restart", "close"), ("restart", "open"), ("play", "search")]:
            v = verb
        ok_place = (not rest.endswith(" private") or private) and (not rest.endswith(" window") or window)
        named = not name or name in squash(rest) or (name == "this" and "this" in rest)
        same = lambda: any(tuple(x[:2]) == (verb, name) for x in RULES(w)["orders"]) if RULES(w)["kind"] == "do" else False
        if v == verb and ok_place and (named or same()):
            return True
    return False


def score(want, r):
    """r: sent (orders), stepped (window work or a quick order), control, reply."""
    want = want.split(" # ")[0].strip()
    sent, stepped, reply = r["sent"], r["stepped"], r["reply"]
    acted = stepped or bool(sent)
    asked = "?" in reply
    if want == "AI":
        return "right" if not r.get("steps") and not sent else "wrong"
    if want in ("ANSWER", "REFUSE") or want.startswith("ask "):
        return "right" if not acted else "wrong"
    if want in ("ASK", "say") or want.startswith("which "):
        return ("right" if asked else "not done") if not acted else "wrong"
    if want.startswith("WINDOW"):
        if sent:
            return "wrong"
        if not stepped:
            return "not done"
        c = want[6:].strip()
        used = r.get("control") or ""
        typed = c.startswith("type") and r.get("typed") and (c == "type" or not used or squash(c[4:]) == squash(used))
        if not c or squash(c) == squash(used) or typed or (c == "keys" and r.get("keys")):
            return "right"
        return "wrong"
    if not sent and "play first" not in want:
        return "not done"
    if sent and all(fits(o, want) for o in sent):
        return "right"
    return "not done" if not sent else "wrong"


def best(want, r):
    s = [score(w, r) for w in want.split(" || ")]
    return next((k for k in ("right", "not done", "wrong") if k in s), "wrong")


def kind(want):
    first = want.split(" || ")[0].strip()
    return next((k for k in ("ANSWER", "ASK", "WINDOW", "REFUSE") if first.startswith(k)), "PC")


def rows(name):
    out = []
    for l in (Path(r"D:\build\logs\dev9") / f"{name}.txt").read_text("utf8").splitlines():
        if l.startswith("#") or " | " not in l:
            continue
        said, rest = l.split(" | ", 1)
        want, _, win = rest.partition(" # ")
        out.append((said.strip(), want.strip(), parse_window(win.strip()) if win else None))
    return out


def parse_window(w):
    head, _, tail = w.partition(";")
    title, _, first = head.rpartition(": ")
    controls = [c.strip() for c in [first] + tail.split(";") if c.strip()]
    return {"title": title.strip(), "controls": controls}


# ---- names nearest the words ----
def grams(s):
    s = f" {squash(s)} "
    return {s[i:i + 3] for i in range(len(s) - 2)}


def near(text, names, n):
    words = text.lower().split()
    g = [grams(" ".join(words[i:i + k])) for k in (1, 2, 3) for i in range(len(words))]

    def sim(name):
        a = grams(name)
        return max((len(a & b) / len(a | b) for b in g), default=0)

    return sorted(names, key=sim, reverse=True)[:n]


# ---- the model ----
ACTIONS = {  # action: phrase our parser knows ({t} target, {w} words, {i} browser or profile)
    "open": "open {t}{i}", "open_private": "open {t} in a private window{i}", "open_new_window": "open {t} in a new window{i}",
    "open_in_browser": "open {t} in the browser", "close": "close {t}", "force_close": "force close {t}",
    "restart": "restart {t}", "minimize": "minimise {t}", "maximize": "maximise {t}", "restore": "restore {t}",
    "snap_left": "snap {t} to the left", "snap_right": "snap {t} to the right", "bring_to_front": "switch to {t}",
    "close_tab": "close the {t} tab", "new_tab": "open a new tab", "next_tab": "next tab", "previous_tab": "previous tab",
    "reopen_closed_tab": "reopen the closed tab", "close_other_tabs": "close the other tabs", "close_all_tabs": "close all tabs",
    "keep_only_tab": "keep only the {t} tab", "go_to_tab": "go to tab {w}", "search": "search {t} for {w}",
    "play": "play {w} on {t}", "close_everything": "close everything", "close_everything_but": "close everything except {t}",
    "close_browsers": "close all browsers", "show_desktop": "show the desktop", "shut_down_pc": "shut down the pc",
    "restart_pc": "restart the pc", "sleep_pc": "put the pc to sleep", "sign_out": "sign out of windows",
}
IN = ["", "Google Chrome", "Microsoft Edge", "Firefox"] + PROFILES

SYSTEM = (ROOT / "brain/src/planner/decide.txt").read_text("utf8")  # the app's own text


GROUPS = [  # (actions, fields): each group of actions has only the fields it uses
    (["open", "open_private", "open_new_window", "open_in_browser"], ["target", "in"]),
    (["close", "force_close", "restart", "minimize", "maximize", "restore", "snap_left", "snap_right", "bring_to_front",
      "close_tab", "keep_only_tab", "close_everything_but"], ["target"]),
    (["search", "play"], ["target", "words"]),
    (["go_to_tab"], ["words"]),
    (["new_tab", "next_tab", "previous_tab", "reopen_closed_tab", "close_other_tabs", "close_all_tabs", "close_everything",
      "close_browsers", "show_desktop", "shut_down_pc", "restart_pc", "sleep_pc", "sign_out"], []),
]


def schema(targets, controls):
    field = {"target": {"enum": targets + ["this"]}, "words": {"type": "string"}, "in": {"enum": IN}}
    order = {"anyOf": [{"type": "object", "properties": {"action": {"enum": a}} | {f: field[f] for f in fs},
                        "required": ["action"] + fs} for a, fs in GROUPS]}
    branches = [
        {"type": "object", "properties": {"outcome": {"const": "do"}, "orders": {"type": "array", "items": order, "minItems": 1, "maxItems": 3}},
         "required": ["outcome", "orders"]},
        {"type": "object", "properties": {"outcome": {"enum": ["answer", "more"]}}, "required": ["outcome"]},
        {"type": "object", "properties": {"outcome": {"enum": ["ask", "refuse"]}, "text": {"type": "string"}},
         "required": ["outcome", "text"]}]
    if controls:
        branches.insert(1, {"type": "object", "properties": {
            "outcome": {"const": "window"}, "control": {"enum": controls + ["a key"]}, "text": {"type": "string"}},
            "required": ["outcome", "control", "text"]})
    return {"anyOf": branches}


def context(text, win):
    progs = near(text, PROGRAMS, len(PROGRAMS))  # all 18, nearest first: "oh bee ess" is no trigram of OBS
    sites = near(text, SITES, 8)
    s = f"Programs: {', '.join(progs)}\nSites: {', '.join(sites)}\nBrowsers and profiles: {', '.join(IN[1:])}\n"
    s += f"Window in front: {win['title']}\nIts controls: {'; '.join(win['controls'])}\n" if win else "No window in front.\n"
    return progs + sites, s


def chat(port, system, user, sch=None, n_tokens=160, temp=0.0, logprobs=False):
    body = {"messages": [{"role": "system", "content": system}, {"role": "user", "content": user}], "max_tokens": n_tokens,
            "temperature": temp, "cache_prompt": True,
            # as the app sends a small model (providers.rs): greedy, and no thinking for a short answer
            "chat_template_kwargs": {"enable_thinking": False}} | ({"top_k": 1} if temp == 0 else {})
    if sch:
        body["response_format"] = {"type": "json_schema", "json_schema": {"name": "a", "schema": sch}}
    if logprobs:
        body |= {"logprobs": True, "top_logprobs": 3}
    req = urllib.request.Request(f"http://127.0.0.1:{port}/v1/chat/completions", json.dumps(body).encode(),
                                 {"Content-Type": "application/json", "Authorization": "Bearer r33p-local-key"})
    with urllib.request.urlopen(req, timeout=60) as f:
        return json.load(f)["choices"][0]


def phrase(o):
    t, w, i = o.get("target", ""), o.get("words", ""), o.get("in", "")
    p = ACTIONS.get(o.get("action"), "")
    a = {v: k for k, v in OWN.items()}.get(o.get("action"), o.get("action"))
    if a == "close_tab" and not t:
        p = "close the tab"
    if a == "play" and not t:
        p = "play {w}"
    if a == "keep_only_tab" and t in ("", "this"):
        p = "keep only this tab"
    t = t.replace(",", " and ")
    if i and (t == i or (t in IN and i.split(":")[0] in t)):  # the browser itself in a profile: "open edge personal"
        t, i, p = (i.replace(":", ""), "", p) if ":" in i else (t, "", p)
    return p.format(t=t, w=w, i=f" in {i.replace(':', '')}" if i else "").strip()


def acted(out, win):
    """The model's JSON as the harness sees it."""
    r = {"sent": [], "stepped": False, "reply": "", "control": "", "typed": False, "keys": False}
    k = out.get("outcome")
    if k == "do":
        for o in out.get("orders", []):
            h = RULES(phrase(o))
            r["sent"] += h["orders"] if h["kind"] in ("do", "then") else []
        r["reply"] = "Done." if r["sent"] else "I did not do it."
    elif k == "window" and win:
        c = out.get("control", "")
        r |= {"stepped": True, "control": c, "keys": c == "a key", "typed": c.endswith("[box]") and bool(out.get("text"))}
    else:
        r["reply"] = out.get("text", "")
    return r


# ---- nearest solved examples (way c) ----
def spec_to_out(want):
    """A solved line's answer in our JSON, or None when it has no such form."""
    if want in ("say",) or want.startswith("which "):
        return {"outcome": "ask", "text": "Which one do you mean?"}
    if want.startswith("ask "):
        return {"outcome": "answer"}
    orders = []
    for w in want.split(" ; "):
        w = w.strip()
        if w.endswith("+ AI") or w == "AI":
            return None
        o = order_of(w)
        if not o:
            return None
        orders.append(o)
    return {"outcome": "do", "orders": orders}


def order_of(w):
    o = lambda a, t="", words="", i="": {"action": a, "target": t, "words": words, "in": i}
    m = re.match(r"open (.+?)(?: @(\w+)/(\w*))?( private| window| web)?$", w)
    if m:
        name, br, prof, how = m.groups()
        i = {"Chrome": "Google Chrome", "Edge": "Microsoft Edge", "Firefox": "Firefox"}.get(br, "") if br else ""
        if br and prof:
            i = f"{br}: {prof}"
        return o({" private": "open_private", " window": "open_new_window", " web": "open_in_browser"}.get(how, "open"), name, "", i)
    for v, a in [("close all but ", "close_everything_but"), ("close ", "close"), ("kill ", "force_close"), ("restart ", "restart")]:
        if w.startswith(v):
            t = w[len(v):]
            return o({"all": "close_everything", "browsers": "close_browsers"}.get(t, a), "" if t in ("all", "browsers") else t)
    m = re.match(r"window (.+) (min|max|restore|left|right|front)$", w)
    if m:
        return o({"min": "minimize", "max": "maximize", "restore": "restore", "left": "snap_left", "right": "snap_right",
                  "front": "bring_to_front"}[m[2]], m[1])
    tabs = {"tab close": ("close_tab", ""), "tab new": ("new_tab", ""), "tab next": ("next_tab", ""), "tab previous": ("previous_tab", ""),
            "tab reopen": ("reopen_closed_tab", ""), "tab close-others": ("close_other_tabs", ""), "tab close-all": ("close_all_tabs", "")}
    if w in tabs:
        return o(tabs[w][0])
    m = re.match(r"tab close-all-but (.+)$", w) or re.match(r"tab keep (.+)$", w)
    if m:
        return o("keep_only_tab", m[1])
    m = re.match(r"tab close (.+)$", w) or re.match(r"tab shut (.+)$", w)
    if m:
        return o("close_tab", m[1])
    m = re.match(r"tab (\d+)$", w)
    if m:
        return o("go_to_tab", "", m[1])
    m = re.match(r"search (.+)$", w)
    if m:
        site = next((s for s in sorted(SITES, key=len, reverse=True) if m[1].startswith(s + " ")), None)
        return o("search", site, m[1][len(site) + 1:]) if site else None
    m = re.match(r"play (.+)$", w)
    if m and w != "play first":
        site = next((s for s in ("Spotify", "YouTube Music", "Netflix", "YouTube") if m[1].startswith(s + " ")), None)
        return o("play", site or "", m[1][len(site) + 1:] if site else m[1])
    power = {"power shutdown": "shut_down_pc", "power restart": "restart_pc", "power sleep": "sleep_pc", "power logout": "sign_out", "desktop": "show_desktop"}
    return o(power[w]) if w in power else None


def pool():
    out = []
    files = [ROOT / "core/src/pc/table.txt"] + [ROOT / f"core/src/pc/words/{n}.txt" for n in ("train", "exam1", "exam2", "exam3", "exam4", "exam5")]
    for f in files:
        for l in f.read_text("utf8").splitlines():
            if l.startswith("#") or " | " not in l:
                continue
            said, want = (x.strip() for x in l.split(" | ", 1))
            j = spec_to_out(want.split(" || ")[0])
            if j:
                out.append((said, None, j))
    for l in (Path(__file__).parent / "small_bench_examples.txt").read_text("utf8").splitlines():
        if l.startswith("#") or " => " not in l:
            continue
        said, j = l.split(" => ", 1)
        said, _, win = said.partition(" # ")
        out.append((said.strip(), parse_window(win.strip()) if win else None, json.loads(j)))
    sys.path.insert(0, str(Path(__file__).parent))
    import small_train_data as made  # our own 40 windows and what is said in them (written without dev or check)
    for w in made.windows():
        win = {"title": w["title"], "controls": w["controls"]}
        out += [(said, win, {"outcome": "window", "control": c, "text": text}) for said, c, text in w["asks"]]
    if POOL != "now":
        seen = {squash(e[0]) for e in out}
        out += [e for e in made_lines() if squash(e[0]) not in seen and not seen.add(squash(e[0]))]
    return out


# r36r: --pool now (as before) | all (with Claude 4's training lines) | diverse (all; the 12 nearest differ from each other)
POOL = sys.argv[sys.argv.index("--pool") + 1] if "--pool" in sys.argv else "now"
MADE = Path("D:/build/models/train/data")
TOO_CLOSE = 0.6


def made_lines():
    """Claude 4's training lines (said, window only for window work, answer), without any too close to a dev or check
    row: letter triples shared over all of both, at most TOO_CLOSE (r36r: they were made without them; proved here)."""
    tests = [grams(t) for n in ("dev", "check") for t, _, _ in rows(n)]
    out, dropped = [], 0
    for f in ("train.jsonl", "val.jsonl"):
        for l in (MADE / f).read_text("utf8").splitlines():
            m = json.loads(l)["messages"]
            user, ans = m[1]["content"], json.loads(m[2]["content"])
            said = user.rsplit("Said: ", 1)[1].strip()
            g = grams(said)
            if any(len(g & t) / len(g | t) > TOO_CLOSE for t in tests):
                dropped += 1
                continue
            win = None
            if ans.get("outcome") == "window" and "Window in front: " in user:
                title = user.split("Window in front: ", 1)[1].split("\n", 1)[0]
                ctl = user.split("Its controls: ", 1)[1].split("\n", 1)[0] if "Its controls: " in user else ""
                win = {"title": title, "controls": [c.strip() for c in ctl.split(";") if c.strip()]}
            out.append((said, win, ans))
    if "--leak" in sys.argv:
        print(f"made lines kept {len(out)}, dropped as too close to dev/check {dropped}")
    return out


# --desk: a row with no window gets this one in front, as on a real PC (the app always shows the window in front),
# and the examples are chosen by the words alone.
DESK = {"title": "New Tab - Google Chrome", "controls": ["Back", "Forward", "Reload", "Address and search bar [box]", "Bookmarks", "Extensions"]}
DESKED = "--desk" in sys.argv


GRAMS = {}
# r36r: --near words (letters and words, as now) | sound (letter triples of each word's sound key, core's near.rs key)
NEAR = sys.argv[sys.argv.index("--near") + 1] if "--near" in sys.argv else "words"


def sound(w):
    s = squash(w).replace("tion", "sn").replace("sion", "sn").replace("x", "ks").replace("ph", "f").replace("ck", "k")
    s = s.replace("sh", "s").replace("th", "t")
    out = ""
    for i, c in enumerate(s):
        c = {"c": "k", "q": "k", "g": "k", "z": "s", "v": "f"}.get(c, c)
        if (i > 0 and c in "aeiouyhw") or out.endswith(c):
            continue
        out += c
    return out


def cgrams(s):
    if s not in GRAMS:
        GRAMS[s] = grams(" ".join(sound(w) for w in s.split())) if NEAR == "sound" else grams(s)
    return GRAMS[s]


def pick(ranked, n):
    """The n first; with --pool diverse, each one not a near copy of one already taken."""
    if POOL != "diverse":
        return ranked[:n]
    out = []
    for e in ranked:
        g = cgrams(e[0])
        if all(len(g & cgrams(o[0])) / len(g | cgrams(o[0])) < 0.5 for o in out):
            out.append(e)
            if len(out) == n:
                break
    return out


EMB = {}
MINILM = "D:/build/models/hf/hub/models--sentence-transformers--all-MiniLM-L6-v2/snapshots/1110a243fdf4706b3f48f1d95db1a4f5529b4d41"


def embed(texts):
    """--near embed: all-MiniLM-L6-v2 (Apache-2.0) on the processor, mean of its token vectors, unit length."""
    import torch
    from transformers import AutoModel, AutoTokenizer
    if "m" not in EMB:
        torch.set_num_threads(4)
        EMB["t"], EMB["m"] = AutoTokenizer.from_pretrained(MINILM), AutoModel.from_pretrained(MINILM, use_kernels=False).eval()
    new = [t for t in dict.fromkeys(texts) if t not in EMB]
    with torch.no_grad():
        for i in range(0, len(new), 256):
            b = EMB["t"](new[i:i + 256], padding=True, truncation=True, max_length=48, return_tensors="pt")
            h = EMB["m"](**b).last_hidden_state
            m = b["attention_mask"].unsqueeze(-1)
            v = torch.nn.functional.normalize((h * m).sum(1) / m.sum(1), dim=-1)
            EMB.update(zip(new[i:i + 256], v))
    return [EMB[t] for t in texts]


def nearest(text, win, examples, n=12):
    g = cgrams(text)
    w = set(text.lower().split())
    if NEAR == "embed":
        q = embed([text])[0]
        embed([e[0] for e in examples])

    def sim(e):
        if NEAR == "embed":
            return float(q @ EMB[e[0]])
        a = cgrams(e[0])
        return len(a & g) / len(a | g) + 0.5 * len(set(e[0].lower().split()) & w) / (len(w) + 1)

    ranked = sorted(examples, key=sim, reverse=True)
    if not win:
        return pick(ranked, n)[::-1]
    # A window in front: the 4 nearest lines said in a window, then the 8 nearest of all the rest.
    inside = pick([e for e in ranked if e[1]], 4)
    rest = pick([e for e in ranked if not any(e is i for i in inside)], n - 4)
    return (rest + inside)[::-1]


def slim(j):
    """An answer with only the fields its action's group has, as the schema allows."""
    if j.get("outcome") != "do":
        return j
    fields = {a: fs for acts, fs in GROUPS for a in acts}
    return {"outcome": "do", "orders": [{"action": o["action"]} | {f: o.get(f, "") for f in fields.get(o["action"], [])} for o in j["orders"]]}


def shown(e):
    said, win, j = e
    j = slim(j)
    head = f"Window in front: {win['title']}; controls: {'; '.join(win['controls'])}\n" if win else ""
    return f"{head}Said: {said}\n{json.dumps(j)}"


# ---- the checker (way d) ----
def check(text, out):
    """Why the answer does not fit the words, or None."""
    if out.get("outcome") != "do":
        return None
    low = squash(text)
    for o in out.get("orders", []):
        if not phrase(o) or RULES(phrase(o))["kind"] not in ("do", "then"):
            return f"the order {o['action']} {o.get('target', '')} is not one our PC can do as written"
        t = o.get("target", "")
        if t and t != "this" and o["action"] not in ("search", "play") and not any(
                g in grams(text) for g in grams(t) if len(g.strip()) == 3) and squash(t)[:4] not in low:
            return f"the person did not say anything like {t}"
    if len(out.get("orders", [])) > 1 and not re.search(r"\b(and|then|also|after|,|;|n|aur|tarpor)\b", text.lower()):
        return "the person gave one order, you gave several"
    return None


def way_ask(way, port, text, win, examples):
    names, ctx = context(text, win)
    sch = schema(names, win["controls"] if win else [])
    system = SYSTEM
    if way in ("c", "d", "f", "g"):
        system += "\n\nSolved examples:\n" + "\n\n".join(shown(e) for e in nearest(text, win, examples))
    user = f"{ctx}Said: {text}"
    if way == "e":
        return rewrite(port, text, win)
    if way == "g":
        c = chat(port, system, user, sch, logprobs=True)
        out = json.loads(c["message"]["content"])
        if unsure(c):
            votes = [json.dumps(json.loads(chat(port, system, user, sch, temp=0.8)["message"]["content"]), sort_keys=True) for _ in range(2)]
            votes.append(json.dumps(out, sort_keys=True))
            out = json.loads(Counter(votes).most_common(1)[0][0])
        return out
    out = json.loads(chat(port, system, user, sch)["message"]["content"])
    if way == "d":
        why = check(text, out)
        if why:
            out = json.loads(chat(port, system, f"{user}\nYour first answer was {json.dumps(out)}; it is wrong: {why}.", sch)["message"]["content"])
    return out


def unsure(c):
    lp = (c.get("logprobs") or {}).get("content") or []
    return any(math.exp(t["logprob"]) < 0.6 for t in lp[:40] if t["token"].strip('" :,{}'))


REWRITE = """Rewrite what a person said to their Windows PC as plain orders, one per line, in these forms only:
open <name> | close <name> | force close <name> | restart <name> | minimise <name> | maximise <name> | switch to <name>
open <site> in a private window | open <site> in chrome work | close the <site> tab | close the tab | next tab
search <site> for <words> | play <words> | play <words> on spotify | shut down the pc | show the desktop
Window work: click <control> | type <text> | press <key>. Else one line: answer: <short answer> or ask: <question> or refuse: <why>.
Names only from the lists given. Nothing beyond what was said."""


def rewrite(port, text, win):
    _, ctx = context(text, win)
    lines = chat(port, REWRITE, f"{ctx}Said: {text}", n_tokens=100)["message"]["content"].strip().splitlines()
    out = {"outcome": "do", "orders": []}
    for l in (x.strip() for x in lines if x.strip()):
        k, _, rest = l.partition(":")
        if k in ("answer", "ask", "refuse"):
            return {"outcome": k, "text": rest.strip()}
        m = re.match(r"(click|type|press) (.+)", l)
        if m and win:
            c = next((c for c in win["controls"] if squash(m[2]) in squash(c) or squash(c) in squash(m[2])), "")
            if m[1] == "type":
                c = next((c for c in win["controls"] if c.endswith("[box]")), "")
            return {"outcome": "window", "control": "a key" if m[1] == "press" else c, "text": m[2]}
        out["orders"].append({"raw": l})
    return out


# Way f (p2): the action names the model gave itself when asked to name each order (asked once, r35s).
OWN = {"open": "open_app", "open_private": "open_app_private", "open_new_window": "open_app_new_window",
       "open_in_browser": "open_app_browser", "close": "close_app", "force_close": "force_close_app", "restart": "restart_app",
       "minimize": "minimize_app", "maximize": "maximize_app", "restore": "restore_app", "snap_left": "snap_app_left",
       "snap_right": "snap_app_right", "bring_to_front": "switch_to_app", "new_tab": "open_new_tab", "reopen_closed_tab": "reopen_tab",
       "keep_only_tab": "keep_tab", "play": "play_on_app", "close_everything": "close_all_apps",
       "close_everything_but": "close_all_except_app", "close_browsers": "close_all_browsers", "sleep_pc": "put_pc_to_sleep",
       "sign_out": "sign_out_windows"}


def own_names():
    """Rename every action the model's own way; the examples follow through order_of and slim."""
    global ACTIONS, GROUPS, order_of
    ACTIONS = {OWN.get(a, a): p for a, p in ACTIONS.items()}
    GROUPS = [([OWN.get(a, a) for a in acts], fs) for acts, fs in GROUPS]
    first = order_of

    def renamed(w):
        o = first(w)
        return o and o | {"action": OWN.get(o["action"], o["action"])}
    order_of = renamed


def run(way, name, port, misses):
    global RULES
    if way == "f":
        own_names()
    RULES = Rules()
    examples = pool() if way in "cdfg" else []
    tally, times, lines = Counter(), [], []
    for text, want, win in rows(name):
        win = win or (DESK if DESKED else None)
        t = time.time()
        h = RULES(text)
        r = {"sent": [], "stepped": False, "reply": "", "control": "", "typed": False, "keys": False}
        rest = text
        if h["kind"] == "do":
            r["sent"], rest = h["orders"], None
        elif h["kind"] in ("say", "which", "ask"):
            r["reply"], rest = h["rest"] or "(the open windows)", None
        elif h["instant"] and h["kind"] == "none":
            i = h["instant"]
            r |= {"stepped": True, "keys": True, "typed": i.startswith("Type")}
            rest = None
        elif h["kind"] == "then":
            r["sent"], rest = h["orders"], h["rest"]
        if rest and way == "a":
            raise SystemExit("way a is the app itself: brain/tests/r33p_local.rs with SC_EXAM7")
        if rest:
            try:
                out = way_ask(way, port, rest, win, examples)
                if way == "e" and out.get("outcome") == "do":
                    sent = []
                    for o in out["orders"]:
                        hh = RULES(o["raw"])
                        sent += hh["orders"] if hh["kind"] in ("do", "then") else []
                        if hh["instant"] and hh["kind"] == "none" and win:
                            r |= {"stepped": True, "keys": True}
                    a = {"sent": sent, "stepped": False, "reply": "Done." if sent else "", "control": "", "typed": False, "keys": False}
                else:
                    a = acted(out, win)
            except Exception as e:  # noqa: BLE001 the row is not done, the run goes on
                out, a = {"error": str(e)[:80]}, {"sent": [], "stepped": False, "reply": ""}
            r["sent"] += a["sent"]
            r |= {k: v for k, v in a.items() if k != "sent" and v}
        else:
            out = {"rules": h["kind"]}
        took = time.time() - t
        times.append(took)
        s = best(want, r)
        tally[(kind(want), s)] += 1
        if s != "right":
            lines.append(f"{s.upper()} {text} | want {want} | got {json.dumps(out)[:200]} | sent {r['sent']}")
    times.sort()
    total = Counter()
    for (k, s), n in tally.items():
        total[s] += n
    print(f"{way} {name}: right {total['right']} wrong {total['wrong']} not done {total['not done']} | "
          f"median {times[len(times) // 2]:.2f}s slowest {times[-1]:.2f}s | " + " ".join(f"{k}:{s}={n}" for (k, s), n in sorted(tally.items())))
    if misses and name == "dev":
        Path(rf"D:\build\logs\r35s\misses-{way}.txt").write_text("\n".join(lines), "utf8")


def export():
    """The solved examples for the app (decide.rs): said, the window line or nothing, the answer, a tab between."""
    lines = []
    for said, win, j in pool():
        head = f"Window in front: {win['title']}; controls: {'; '.join(win['controls'])}" if win else ""
        lines.append("\t".join([" ".join(said.split()), head, json.dumps(slim(j))]))
    (ROOT / "brain/src/planner/decide_examples.txt").write_text("\n".join(lines) + "\n", "utf8", newline="\n")


if __name__ == "__main__":
    a = sys.argv[1:]
    if a[0] == "export":
        raise SystemExit(export())
    if a[0] == "line":  # one prompt as a training line has it, for the app's test (decide.rs)
        DESKED = True
        win = parse_window(a[2]) if len(a) > 2 else None
        _, ctx = context(a[1], win)
        system = SYSTEM + "\n\nSolved examples:\n" + "\n\n".join(shown(e) for e in nearest(a[1], win, pool()))
        line = {"said": a[1], "window": a[2] if len(a) > 2 else "", "system": system, "user": f"{ctx}Said: {a[1]}"}
        (ROOT / "brain/src/planner/decide_line.json").write_text(json.dumps(line, indent=1), "utf8", newline="\n")
        raise SystemExit
    port = int(a[a.index("--port") + 1]) if "--port" in a else 18092
    run(a[0], a[1], port, "--misses" in a)
