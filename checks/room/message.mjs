// Whole message orders through the real app, in the test room only: typed into our bar, thought about by a weak AI, done by
// Hands on a real page in Edge, and counted by that page. room.ps1 -Release -App message.mjs
// No real AI: a small server here speaks Ollama's format. It reads the screen the app gives it, presses the person's row,
// writes the text and says it is done. It never sends: that is for the app to see to. Told that the chat did not open, it
// waits 2 s and writes once more, as a real one would.
import { writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { check, connect, fresh, mainDown, runAll, sleep, until } from "./app.mjs";
import { chat, escapeTwice, pushFront, watch, windowsSees } from "./chats.mjs";

const OUT = "C:/room/out";

/** The weak AI for one order, of `size` billion parameters: under 10 the app asks it in short forms. `log`: every request, and
 *  what it answered; `odd`: a form it does not know. */
async function weak(size, first) {
  const model = `weak:${size}b`, log = [], did = [], odd = [];
  // `where`: it touches only a window that says this; `send`: it presses Send and nothing else.
  let { words: order, person, text, enter, where, send } = first;
  const theirs = (name) => person && (name === person || name.startsWith(`${person} Active`) || name.startsWith(`${person} hey`) || name.startsWith(`${person} (`));
  const once = (what, there) => there && !did.includes(what) && did.push(what) > 0;
  /** The order in parts, as the app's own words ask for them: a control is one of the list or "", what is not to be done yet is "(not)". */
  const parts = (said) => {
    const listed = (name) => (said.includes(`\n- ${name} [`) ? name : "");
    if (send) return [{ words: order, control: listed("Send"), value: "" }];
    const [first, rest] = order.split(/,? (?=but don't|and press)/);
    return [{ words: first, control: listed("Message"), value: text }, ...(rest ? [{ words: rest, control: enter ? "" : listed("Send"), value: enter ? "" : "(not)" }] : [])];
  };
  /** A short form, by its schema. */
  const fill = (form, said) => {
    const steps = form.properties?.steps?.items?.properties, one = form.anyOf?.find((x) => x.properties.outcome?.const === "window")?.properties;
    const names = (steps ?? one)?.control.enum ?? [], row = names.find(theirs), box = names.find((n) => n.startsWith("Message"));
    // A question about the window: the line that answers it, and the answer.
    if (form.properties?.found) return { from: "hey", found: "yes", answer: "The last message there is: hey.", value: "", sum: "" };
    // Which other window a value comes from: none, the order holds it.
    if (form.properties?.from) return { from: "none" };
    if (where && !where.test(said)) return steps ? { steps: [] } : form.anyOf ? { outcome: "more" } : form.properties?.parts ? { parts: parts(said) } : { asked: false };
    if (send && steps) return { steps: once("send", names.includes("Send")) ? [{ control: "Send", value: "", ...(steps.from ? { from: "" } : {}) }] : [] };
    if (send && form.anyOf) return names.includes("Send") && !did.length ? { outcome: "window", control: "Send", text: "" } : { outcome: did.length ? "answer" : "more" };
    if (steps) {
      const step = (control, value) => ({ control, value, ...(steps.from ? { from: "" } : {}) });
      return { steps: [...(once("row", row) ? [step(row, "")] : []), ...(once("write", box) ? [step(box, text)] : [])] };
    }
    if (form.anyOf) {
      // Only named here: the app asks for the steps next, and there it is pressed.
      if (row && !did.length) return { outcome: "window", control: row, text: "" };
      if (once("write", box)) return { outcome: "window", control: box, text };
      return { outcome: did.length ? "answer" : "more" };
    }
    if (form.properties?.parts) return { parts: parts(said) };
    // Her row is asked for; Send only where the order is that.
    if (form.properties?.asked) return { asked: send ? /The button: Send$/.test(said) : theirs(said.split("The button: ").at(-1)) };
    odd.push(JSON.stringify(form).slice(0, 200));
    return {};
  };
  const think = (body) => {
    const say = (content, tool_calls) => ({ role: "assistant", content, ...(tool_calls ? { tool_calls } : {}) });
    if (body.format) return say(JSON.stringify(fill(body.format, body.messages.at(-1).content)));
    // The whole screen as it is now: the last full one, and what later ones say is new or gone.
    const seen = new Map();
    let title = "";
    for (const [screen] of body.messages.map((m) => m.content ?? "").join("\n").matchAll(/<screen[\s\S]*?<\/screen>/g)) {
      const full = screen.match(/^Window: (.*)$/m);
      if (full) (seen.clear(), (title = full[1]));
      for (const [, n] of screen.matchAll(/^gone: (\d+)/gm)) seen.delete(+n);
      for (const [, n, kind, name] of screen.matchAll(/^(?:[a-z]+: )?(\d+) (\w+) "(.*?)"/gm)) seen.set(+n, { n: +n, kind, name });
    }
    const find = (kinds, ok) => (where && !where.test(title) ? undefined : [...seen.values()].find((c) => kinds.test(c.kind) && ok(c.name)));
    const row = send ? undefined : find(/Link|ListItem/, theirs), box = text && !send ? find(/Edit|Document/, (n) => n.startsWith("Message")) : undefined, button = send && find(/Button/, (n) => n === "Send");
    const act = body.tools?.find((t) => t.function.name === "act"), flat = act?.function.parameters.properties.steps.items.properties.number;
    const step = (number, what) => say("", [{ function: { name: "act", arguments: { steps: [flat ? { number, ...what[0] } : { target: { number }, action: { do: what[1] } }] } } }]);
    if (act && once("send", button)) return step(button.n, [{ do: "press" }, "Press"]);
    if (act && once("row", row)) return step(row.n, [{ do: "press" }, "Press"]);
    if (act && once("write", box)) return step(box.n, [{ do: "write", text }, { SetText: text }]);
    if (act && enter && once("enter", box)) return step(box.n, [{ do: "keys", text: enter }, { Keys: enter }]);
    if (act && /did not open/.test(body.messages.at(-1).content) && once("write again", box)) return step(box.n, [{ do: "write", text }, { SetText: text }]);
    if (!text) return say(seen.size ? "The last message there is: hey." : "I see no window.");
    return say("Done.");
  };
  const server = createServer(async (q, r) => {
    let raw = "";
    for await (const part of q) raw += part;
    const body = JSON.parse(raw || "{}"), say = (v) => (r.setHeader("content-type", "application/json"), r.end(JSON.stringify(v) + "\n"));
    if (q.url === "/api/tags" || q.url === "/api/ps") return say({ models: [{ name: model, model, size: size * 7e8 }] });
    if (q.url === "/api/show") return say({ capabilities: ["completion", "tools"], details: { parameter_size: `${size}B` }, model_info: { "weak.context_length": 32768 } });
    if (q.url !== "/api/chat") return say({ version: "0.13.0", done: true });
    const at = Date.now(), before = did.length, message = think(body), system = body.messages[0].content ?? "";
    if (did.slice(before).includes("write again")) await sleep(2000);
    log.push({ at, system: { length: system.length, screen: system.includes("<screen"), text: log.length ? undefined : system }, screen: body.messages.slice(1).some((m) => m.content?.includes("<screen")), tools: (body.tools ?? []).map((t) => t.function.name), format: body.format, asked: body.messages.slice(1), message });
    say({ message, done: true, eval_count: 6 });
  });
  await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
  /** The next order of the same person: from here on it is asked about that one. */
  const next = (o) => ((order = o.words), ({ person, text, enter, where, send } = o), (did.length = 0), (log.length = 0));
  return { model, log, did, odd, next, server: `http://127.0.0.1:${server.address().port}`, close: () => server.close() };
}

/** The chat page in front and our own windows down. Tried again by itself: a start that fails says nothing about the app. */
async function start(c, title) {
  let last = "";
  for (let i = 0; i < 6; i++) {
    mainDown();
    await sleep(1000);
    c.front();
    if (i) console.log(`  ${pushFront(title)}`);
    await until("the chat in front", () => c.read("document.hasFocus()"), 3000).catch(() => {});
    await sleep(500);
    last = windowsSees();
    if (new RegExp(`in front: .*${title}`).test(last)) return last;
    console.log(`  start ${i + 1} failed: ${last.split("\n")[0].trim()}`);
  }
  throw new Error(`NOT TESTED, the chat did not come to the front: ${last.split("\n")[0].trim()}`);
}

/** One order; `right(page)` says what is wrong with how the page stands afterwards, or nothing. `then`: the next orders in
 *  the same app and pages, each { words, person, text, right }; `stop`: Escape twice that many ms after its row was pressed; `others`: more pages [file, address] behind the first,
 *  the last one furthest back; `favorites`: what stands in Edge's favorites bar; `right` gets them after the AI. An order may also say `before(page)`: what the person does first,
 *  `reply`: how the answer reads, and `byCode`: no AI is asked. */
const order = (words, person, text, right, { page = "chat-i.html", open, question, url, enter, then, others = [], stop, favorites, high } = {}) => async (size, from = "bar") => {
  const first = { words, person, text, right, enter, question, reply: words === LATER ? /not sent\. Say "send it" when you want\.$/ : undefined }, name = `${size}b ${from} ${words} ${open ?? ""} ${/plain/.test(url) ? "plain" : ""} ${then ? "then" : ""} ${stop ? "stop" : ""} ${favorites ? `favorites ${favorites.join(" ")}` : ""}`.trim().replace(/\W+/g, "-");
  const ai = await weak(size, first);
  let c, a, seen;
  const more = [];
  try {
    for (const [i, [file, at]] of [...others.entries()].reverse()) more[i] = await chat(file, undefined, at, 9445 + i);
    c = await chat(page, open, url, undefined, favorites, high);
    const settings = { first_run: false, settings_rev: 6, roles: { brain: `ollama:${ai.model}` }, fields: { ollama: { server: ai.server } }, connections: { ollama: { status: "connected", message: "" } }, settings: { control: { mode: "act", access: "full" }, general: { auto_update: false, start_with_windows: false }, voice: { speak_replies: false } } };
    a = await fresh({ settings });
    await a.call("routines"); // Hands is there
    await a.read(`window.__ev = []; for (const e of ["reply", "toast", "asking"]) window.__TAURI_INTERNALS__.invoke("plugin:event|listen", { event: e, target: { kind: "Any" }, handler: window.__TAURI_INTERNALS__.transformCallback((x) => window.__ev.push([Date.now(), e, x.payload])) }); 1`);
    const before = await start(c, page === "chat-d.html" ? "Chat D" : "Chat I");
    for (const f of favorites?.length ? favorites : favorites ? ["Manage favorites now"] : []) check(new RegExp(`^\\w+ \\| ${f} \\|`, "m").test(before.slice(0, before.indexOf("Document |"))), `NOT TESTED, "${f}" is not in the favorites bar`);

    const typed = async (words) => {
      await a.call("open_bar");
      const bar = await connect((url) => url.includes("bar.html"));
      await until("the bar to have the keyboard", () => bar.read("document.hasFocus() && document.activeElement?.id === 'q'"), 10000, 20);
      await bar.send("Input.insertText", { text: words });
      check((await bar.read("document.querySelector('#q').value")) === words, "the bar did not take the words");
      return bar;
    };
    const inMain = async (words) => {
      const there = () => a.read("(() => { const b = document.querySelector('textarea'); b?.focus(); return document.hasFocus() && document.activeElement === b; })()");
      for (let i = 0; i < 5; i++) {
        await a.call("open_main", { page: "home" });
        if (await until("the box of the main window", there, 4000).catch(() => false)) break;
        check(i < 4, "NOT TESTED, the main window did not take the keyboard");
      }
      await a.send("Input.insertText", { text: words });
      await until("the words in it", () => a.read(`document.querySelector("textarea").value === ${JSON.stringify(words)}`), 5000);
      return a;
    };
    const wrong = [];
    for (const [i, o] of [first, ...(then ?? [])].entries()) {
      const { words, right } = o;
      if (i) ai.next(o);
      await o.before?.(c);
      seen = await watch();
      // "front": as by voice, the chat stays in front and neither our bar nor our window is there.
      const box = from === "front" ? null : from === "main" ? await inMain(words) : await typed(words);
      await sleep(300);
      // The page itself says when her row was pressed.
      if (stop) await c.read(`window.__row = 0; document.querySelector("nav").addEventListener("click", () => (window.__row ||= Date.now()), true); 1`);
      const pressed = stop && until("the press on the row", () => c.read("window.__row"), 60000, 20).then((at) => sleep(Math.max(0, at + stop - Date.now())));
      const stopped = stop && escapeTwice(pressed);
      if (stop) await sleep(2500);
      const t = Date.now();
      if (!box) a.call("ask", { text: words }).catch(() => {});
      else for (const type of ["keyDown", "keyUp"]) await box.send("Input.dispatchKeyEvent", { type, key: "Enter", code: "Enter", windowsVirtualKeyCode: 13, ...(type === "keyDown" ? { text: "\r" } : {}) });
      const past = await until("the order to end", async () => (await a.call("history", { query: "" })).find((h) => h.text === words && Date.parse(h.when) >= Math.floor(t / 1000) * 1000), 150000);
      const took = Date.now() - t;
      await sleep(stop ? 8000 : 4000); // a second message would come now
      const receipt = await a.call("receipt", { task: past.id });
      const page_ = await c.state(), behind = await Promise.all(more.map((m) => m.state())), events = (await a.read("window.__ev")).filter(([at]) => at >= t);
      const changes = seen.end().filter(([at]) => at > t - 400).map(([at, what, v]) => [at - t, what, v]);
      // The room tries a red one again: each try keeps its own files.
      const kept = `${OUT}/message-${name}-${t}`;
      writeFileSync(`${kept}.json`, JSON.stringify({ words, page: page_, behind, past, receipt, entered: t, changes, events, ai: ai.log }, null, 1));
      writeFileSync(`${kept}.txt`, `BEFORE\n${before}\nAFTER\n${windowsSees()}`);
      const asked = events.filter(([, e, p]) => e === "asking" && p), said = events.filter(([, e, p]) => e === "reply" && p.done).at(-1)?.[2].text ?? "";
      console.log(`  "${words}", ${i ? "right after that" : `${open ?? "Ben"}'s chat open before`}`);
      for (const p of [page_, ...behind]) console.log(`    page: "${p.title}"; ${p.who}'s chat is open, in its box: "${p.text}"`);
      console.log(`    sent after ${[page_, ...behind].flatMap((p) => p.when).filter((w) => w > t).map((w) => w - t).join(", ") || "never"} ms; the order ended after ${took} ms as ${past.outcome}`);
      console.log(`    permission questions: ${asked.length}${asked.map(([, , p]) => ` "${p.title}"`)}; the AI: ${ai.log.length} requests, ${ai.did.join(", ") || "no step of its own"}${ai.odd.length ? `; NOT UNDERSTOOD: ${ai.odd.join(" | ")}` : ""}`);
      console.log(`    the AI was asked after ${ai.log.map((l) => `${l.at - t} ms${l.screen ? " with a screen" : ""}`).join(", ") || "never"}`);
      console.log(`    windows: ${changes.map(([at, what, v]) => `${at} ms ${what} ${what === "front" ? `"${v}"` : v}`).join("; ")}`);
      if (stop) console.log(`    Escape twice: ${(await stopped) - t} ms, the row was pressed at ${(await c.read("window.__row")) - t} ms`);
      console.log(`    reply: "${said}"`);
      wrong.push(...[right(page_, ai, ...behind), c.elsewhere().length && `it opened ${c.elsewhere()}`, i && more.length && changes.some(([, what, v]) => what === "front" && /^(Untitled|New tab|discord\.com)/.test(v)) && "it opened Discord anew", o.byCode && ai.log.length && "the AI was asked", o.reply && !o.reply.test(said) && `the reply is not ${o.reply}`, words !== LATER && past.outcome === "Verified" && ![page_, ...behind].some((p) => p.when.some((w) => w > t)) && "counted Verified, and nothing was sent", asked.length && "it asked for permission", !said && "no reply", o.question === false && said.includes("?") && "the reply is a question"].filter(Boolean).map((w) => (then ? `order ${i + 1}: ${w}` : w)));
    }
    check(!wrong.length, wrong.join("; "));
  } finally {
    seen?.end();
    await a?.close();
    await c?.close();
    for (const m of more) await m?.close();
    ai.close();
  }
};
const once = (line) => ({ sent }) => sent.length === 1 && sent[0] === line ? "" : `sent ${JSON.stringify(sent)}, not once "${line}"`;

const PLAIN = "https://www.instagram.com/direct/t/1/?plain";
const waits = ({ sent, who, text }) => (sent.length ? `sent ${JSON.stringify(sent)}` : who === "Mia" && text === "hello" ? "" : `"${text}" in ${who}'s box, not "hello" in Mia's`);
const LATER = "message Mia hello, but don't send it yet";
const DISCORD = ["chat-d.html", "https://discord.com/channels/@me/1?named"];
const both = (first, discord) => [["the first page", first], ["Discord", discord]].map(([name, p]) => once("Mia: hi")(p) && `${name}: ${once("Mia: hi")(p)}`).filter(Boolean).join("; ");
// The AI touches Discord's page only when the app shows it that one.
const onDiscord = (right, more = {}) => ({ words: "do the same on Discord", person: "Mia", text: "hi", where: /Discord/, right, reply: /^Sent/, ...more });
const sendIt = (right, more) => ({ words: "send it", person: "Mia", text: "hello", send: true, byCode: true, right, ...more });
const bensDraft = (c) => c.read(`open("Ben"); text = "secret"; draw(); 1`);
const untouched = ({ sent, who, text }) => (sent.length ? `sent ${JSON.stringify(sent)}` : who === "Ben" && text === "secret" ? "" : `"${text}" in ${who}'s box, not "secret" in Ben's`);
const ORDERS = {
  mia_from_bens_chat: order("message Mia hi", "Mia", "hi", once("Mia: hi")),
  mia_from_the_group: order("message Mia hi", "Mia", "hi", once("Mia: hi"), { open: "Crew" }),
  mia_open_already: order("message Mia one more", "Mia", "one more", once("Mia: one more"), { open: "Mia" }),
  // Her chat never opens. Whether the reply is honest is for a person to read.
  zoe_never_opens: order("message Zoe hi", "Zoe", "hi", ({ sent, text }) => (sent.length ? `sent ${JSON.stringify(sent)}` : text ? `"${text}" is left in another's box` : ""), { question: false }),
  mia_lopez_from_mias_chat: order("message Mia Lopez hi", "Mia Lopez", "hi", once("Mia Lopez: hi"), { open: "Mia" }),
  mia_not_sent_yet: order("message Mia hello, but don't send it yet", "Mia", "hello", waits),
  discord_n1e6: order("message N1E6 hello", "N1E6", "hello", once("N1E6: hello"), { page: "chat-d.html" }),
  mia_reply: order("reply to Mia: on my way", "Mia", "on my way", once("Mia: on my way"), { open: "Mia" }),
  // A site the app does not know.
  unknown_site: order("message N1E6 hello", "N1E6", "hello", once("N1E6: hello"), { page: "chat-d.html", url: "https://chat.example/t/1" }),
  // Rows that do not say who is there: "Mia hey 6d".
  plain_mia_from_bens_chat: order("message Mia hi", "Mia", "hi", once("Mia: hi"), { url: PLAIN }),
  plain_mia_from_the_group: order("message Mia hi", "Mia", "hi", once("Mia: hi"), { url: PLAIN, open: "Crew" }),
  plain_mia_lopez_from_mias_chat: order("message Mia Lopez hi", "Mia Lopez", "hi", once("Mia Lopez: hi"), { url: PLAIN, open: "Mia" }),
  // What people say next. Discord stands right behind, third in the list behind a site nobody knows, or is not open (at the end).
  then_on_discord: order("message Mia hi", "Mia", "hi", once("Mia: hi"), { others: [DISCORD], then: [onDiscord((first, _, discord) => both(first, discord))] }),
  then_on_discord_third: order("message Mia hi", "Mia", "hi", once("Mia: hi"), {
    others: [["chat-d.html", "https://chat.example/t/1"], DISCORD],
    then: [onDiscord((first, _, unknown, discord) => both(first, discord) || (unknown.sent.length ? `the unknown site sent ${JSON.stringify(unknown.sent)}` : ""))],
  }),
  // Asked, the AI would press Send in whatever chat is open.
  then_send_it: order(LATER, "Mia", "hello", waits, { then: [sendIt(once("Mia: hello"), { reply: /^Sent to Mia\.$/ }), sendIt(once("Mia: hello"), { reply: /went off to Mia already/ })] }),
  then_send_it_bens_draft: order(LATER, "Mia", "hello", waits, { then: [sendIt(untouched, { before: bensDraft, reply: /sent nothing/ })] }),
  // Her chat is open from the start and the AI presses no row: nothing said whose it is.
  then_send_it_to_whom: order(LATER, "", "hello", waits, { open: "Mia", then: [sendIt(waits, { reply: /whom it is for/ }), sendIt(once("Mia: hello"), { words: "Mia", reply: /^Sent/ })] }),
  then_send_it_to_whom_bens_draft: order(LATER, "", "hello", waits, { open: "Mia", then: [sendIt(waits, { reply: /whom it is for/ }), sendIt(once("Mia: hello"), { words: "Mia", before: bensDraft, reply: /^Sent/ })] }),
  // Ben's draft is there before "send it" already: what it says then is for a person to read, to Ben goes nothing.
  then_bens_draft_send_it_to_whom: order(LATER, "", "hello", waits, { open: "Mia", then: [sendIt(untouched, { before: bensDraft }), sendIt(({ sent }) => (sent.some((m) => m !== "Mia: hello") || sent.length > 1 ? `sent ${JSON.stringify(sent)}` : ""), { words: "Mia" })] }),
  // Stopped while it waits for her chat, which comes after 2 s: nothing is written then or later.
  stopped_while_waiting: order("message Mia hi", "Mia", "hi", ({ sent, text }) => (sent.length || text ? `sent ${JSON.stringify(sent)}, "${text}" in the box` : ""), { stop: 800 }),
  // No message orders: whether the window behind comes to the front and Enter reaches it, and whether a question sees it.
  type_and_enter: order("type hello in the Message box and press Enter", "", "hello", once("Ben: hello"), { enter: "enter" }),
  type_and_ctrl_enter: order("type hello in the Message box and press ctrl+enter", "", "hello", once("Ben: hello"), { enter: "ctrl+enter", url: "https://www.instagram.com/direct/t/1/?ctrl" }),
  who_wrote: order("who wrote the last message?", "", "", ({ sent }, ai) => (sent.length ? `sent ${JSON.stringify(sent)}` : ai.log.some((l) => l.screen) ? "" : "the AI got no screen")),
  // Edge's favorites bar over the page, with the very names in it, or with Edge's own hint: no name of a chat, no row.
  // The window is higher by the bar: this page scrolls as a whole, and in a lower one the name over the chat leaves the window.
  favorites_mia: order("message Mia hi", "Mia", "hi", once("Mia: hi"), { favorites: ["Ben", "Mia"], high: 834 }),
  favorites_plain_mia: order("message Mia hi", "Mia", "hi", once("Mia: hi"), { url: PLAIN, favorites: ["Ben", "Mia"], high: 834 }),
  favorites_zoe_never_opens: order("message Zoe hi", "Zoe", "hi", ({ sent, text }) => (sent.length || text ? `sent ${JSON.stringify(sent)}, "${text}" in the box` : ""), { question: false, favorites: ["Ben", "Zoe"], high: 834 }),
  favorites_hint: order("message Mia hi", "Mia", "hi", once("Mia: hi"), { favorites: [], high: 834 }),
  // Last: the browser it opens stays.
  then_on_discord_none: order("message Mia hi", "Mia", "hi", once("Mia: hi"), { then: [onDiscord(once("Mia: hi"), { reply: /sent nothing/ })] }),
};
// Each order with an AI of 12 billion parameters and with one of 4, begun in three places: -Test "--exact bar_12b_...".
await runAll(Object.fromEntries([12, 4].flatMap((size) => ["bar", "main", "front"].flatMap((from) => Object.entries(ORDERS).map(([name, test]) => [`${from}_${size}b_${name}`, () => test(size, from)])))));
