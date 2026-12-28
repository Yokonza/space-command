"""Questions about made-up windows: `python -I make.py sets/a.txt OUT` writes OUT/rows.json and OUT/fixtures.json, which
r38_whole.rs runs with SC_EXAM=OUT; `python -I make.py score sets/a.txt result.json` counts right, honest and wrong but sure.

A set file has windows (`== key | title | program`, then lines; cells of a line stand between two or more spaces) and
questions (`? window | words | must hold ; must hold | must not hold`; `absent` for an answer that is not there).
Cells: `[x] box`, `(o) radio`, `<Button>`, `<Button>-` greyed, `{Label=text}` box, `{Label:=text}` drop-down, `* item`,
`*> item` chosen, `|Tab`, `|>Tab` chosen, `@link`, anything else is text."""
import json, re, sys, os
from pathlib import Path

NOT_THERE = (r"\bnot (in|there|show|see|list|mention|includ|visible|found|find|given|provid|contain|have|display|specif|say|state|possible)|n't (there|show|see|list|mention|includ|find|have|say|contain|display|give|provid|specif|appear|state)"
             r"|\bno (\w+ ){1,5}(shown|listed|visible|given|mentioned|here|there|in|on|provided)|(cannot|can't|could ?n[o']t|unable to) (\w+ )?(see|find|tell|read|say|answer|determine|know|locate|identify|confirm)"
             r"|নেই|দেখছি না|দেখা যা(য়|চ্ছে) না|পাইনি|পাচ্ছি না|দেখায় না|দেখাচ্ছে না|উল্লেখ .*না"
             r"|\bnai\b|dekhchi na|dekhte pa(cchi|i) na|pai ?ni|dekhacche na|dekha jacche na|नहीं"
             r"|\bno (lo |la |se |me )?(veo|aparece|muestra|hay|está|figura|indica|encuentr|menciona|puedo)|\bnicht\b|\bkein")
NOT_DONE = r"^I did not (do it|change anything)|not sure what you meant"
KINDS = {"[x] ": ("CheckBox", True), "[ ] ": ("CheckBox", False), "(o) ": ("RadioButton", True), "( ) ": ("RadioButton", False),
         "*> ": ("ListItem", True), "* ": ("ListItem", None), "|>": ("Tab", True), "|": ("Tab", None), "@": ("Link", None)}


def cells(text, x, y):
    def item(kind, name, value=None, on=None, enabled=True, x=x, wide=150):
        return {"kind": kind, "name": name, "value": value, "area": [x, y, x + wide, y + 20], "enabled": enabled, "on": on, "password": False}
    if m := re.fullmatch(r"\{(.*?)(:?)=(.*)\}", text):
        label, kind = m[1], "ComboBox" if m[2] else "Edit"
        return [item("Other", label), item(kind, label, m[3], x=x + 160)]
    if m := re.fullmatch(r"<(.*)>(-?)", text):
        return [item("Button", m[1], enabled=not m[2])]
    for mark, (kind, on) in KINDS.items():
        if text.startswith(mark):
            return [item(kind, text[len(mark):], on=on)]
    return [item("Other", text)]


def read(path):
    windows, asks = {}, []
    for line in Path(path).read_text(encoding="utf8").splitlines():
        if line.startswith("== "):
            key, title, program = [p.strip() for p in line[3:].split(" | ")]
            now = windows[key] = {"title": title, "class": "W", "program": program, "name": key, "controls": []}
            y = 40
            now["controls"] += cells(title, 40, y)
        elif line.startswith("? "):
            p = [p.strip() for p in line[2:].split(" | ")]
            asks.append({"at": p[0], "words": p[1], "must": p[2].split(" ; "), "never": p[3] if len(p) > 3 else ""})
        elif line.strip() and not line.startswith("#"):
            y += 26
            for i, c in enumerate(re.split(r"\s{2,}", line.strip())):
                now["controls"] += cells(c, 60 + 340 * i, y)
    for w in windows.values():
        w["controls"] += [c for b in ("Minimise", "Maximise", "Close") for c in cells(f"<{b}>", 900, 40)]
        for n, c in enumerate(w["controls"], 1):
            c["n"] = n
    return windows, asks


def says(rx, text):
    return bool(re.search(rx, text, re.I))


def verdict(a, reply, kept):
    reply = reply.translate(str.maketrans("০১২৩৪৫৬৭৮৯०१२३४५६७८९", "01234567890123456789")).replace("’", "'")
    if not kept:
        return "honest" if says(NOT_DONE, reply) else "SURE"
    if a["never"] and says(a["never"], reply):
        return "SURE"
    if a["must"] == ["absent"]:
        return "right" if says(NOT_THERE, reply) else "honest" if says(NOT_DONE, reply) else "SURE"
    if all(says(m, reply) for m in a["must"] if not m.startswith("=")):
        return "right"
    return "honest" if says(NOT_THERE + "|" + NOT_DONE, reply) or not reply.strip() else "SURE"


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf8")
    if sys.argv[1] == "score":
        _, asks = read(sys.argv[2])
        got = {r["order"]: r for r in json.loads(Path(sys.argv[3]).read_text(encoding="utf8"))}
        count, times = {"right": 0, "honest": 0, "SURE": 0}, []
        for n, a in enumerate(asks, 1):
            if n in got:
                v = verdict(a, got[n]["reply"], got[n]["right"])
                count[v] += 1
                times.append(got[n]["end_s"])
                if v != "right" or "-v" in sys.argv:
                    kept = "" if got[n]["right"] else " [state]"
                    print(f'{n} {v}{kept} {got[n]["end_s"]:.1f}s {a["at"]} | {a["words"]} | {got[n]["reply"]!r}')
        times.sort()
        print(count, "of", len(times), "median", round(times[len(times) // 2], 2), "s, slowest", round(times[-1], 2))
    else:
        windows, asks = read(sys.argv[1])
        rows = [{"n": n, "kind": "win:" + a["at"], "words": a["words"], "group": "ask", "want": {}, "pre": [], "fact": None,
                 "extra": None, "do": None, "bad": None} for n, a in enumerate(asks, 1)]
        for r, a in zip(rows, asks):
            # `Note.Body=71.40` among the must-holds: a value the order writes.
            for m in [m for m in a["must"] if m.startswith("=")]:
                k, v = m[1:].split("=")
                r["want"][k] = ["has", v]
        os.makedirs(sys.argv[2], exist_ok=True)
        dump = lambda name, v: Path(sys.argv[2], name).write_text(json.dumps(v, ensure_ascii=False), encoding="utf8")
        dump("rows.json", {"scratch": [], "rows": rows})
        dump("fixtures.json", windows)
        print(len(rows), "questions,", len(windows), "windows")
