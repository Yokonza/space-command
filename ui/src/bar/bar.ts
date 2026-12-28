// The typing bar: one calm line, mode, microphone, send, stop, a short streamed answer below.
// A request sent while one runs waits its turn; the bar counts them ("2 waiting").
// Escape hides it and keeps the draft. Arrow up walks back through earlier requests.
import { inTauri, invoke, listen, listening, type AppState } from "../shared/api";
import { addProof, checkLine, doneLine, stepMarks, taskPill, type Proof } from "../shared/steps";
import { micLabel, micStep } from "../shared/mic";
import { localize, onLang, replied, said, t as tr } from "../lang";
import "./bar.css";

const $ = <T extends HTMLElement>(s: string) => document.querySelector<T>(s)!;
const DRAFT = "sc.bar.draft";

export function mountBar() {
  const words = localize(document.body);
  const card = $(".bar"), input = $<HTMLInputElement>("#q"), send = $<HTMLButtonElement>("#send"), stop = $<HTMLButtonElement>("#stop"), mic = $<HTMLButtonElement>("#mic");
  const modes = $(".modes"), answer = $(".answer"), note = $(".note"), steps = $(".steps"), queue = $(".queue"), cards = $(".cards");
  let app: AppState | null = null;
  let running: string | null = null;
  let replyId = "";
  let talking = false;
  let waiting = 0; // requests sent while another ran; the app runs them in order
  // Earlier requests are History's, so "Keep history for" rules them too. The list older versions kept here goes.
  let past: string[] = [];
  localStorage.removeItem("sc.bar.past");
  const readPast = () => void invoke("history", { query: "" }).then((h) => (past = [...new Set(h.map((x) => x.text))].slice(0, 50)), () => {});
  let back = -1;

  const early = input.value; // typed while this page loaded: it takes the draft's place, as typing over the selected draft does
  input.value = early || (localStorage.getItem(DRAFT) ?? "");
  const sync = () => {
    stop.hidden = !running;
    $("#say").hidden = !!running; // Stop takes its place: the line keeps its width

    send.setAttribute("aria-label", running ? tr("Send next") : tr("Send"));
    send.disabled = !input.value.trim();
    queue.textContent = waiting ? tr("{n} waiting", { n: waiting }) : "";
    mic.setAttribute("aria-pressed", String(talking));
    mic.setAttribute("aria-label", micLabel(app?.settings.voice.mode ?? "hold", talking));
  };

  // Words longer than English leave no room to type: the modes then take a line of their own.
  const fit = () => {
    card.classList.remove("two");
    card.classList.toggle("two", input.clientWidth < 120);
  };
  void document.fonts?.ready.then(fit);

  const open = () => {
    readPast();
    card.classList.remove("in");
    void card.offsetWidth; // restart the spring
    card.classList.add("in");
    input.focus();
    input.select();
  };
  const close = async () => {
    localStorage.setItem(DRAFT, input.value);
    if (inTauri) (await import("@tauri-apps/api/window")).getCurrentWindow().hide();
  };
  const resize = async () => {
    if (!inTauri) return;
    const w = await import("@tauri-apps/api/window");
    const dpi = await import("@tauri-apps/api/dpi");
    // offsetHeight: the bar's own height, also while `bar-in` still scales it
    w.getCurrentWindow().setSize(new dpi.LogicalSize(460, card.offsetHeight + 24));
  };
  new ResizeObserver(() => void resize()).observe(card);

  const say = (text: string, kind: "" | "err" | "ok" = "") => {
    // A failure's reason is already the answer: said once, not again here (both are read aloud).
    text = said(text);
    note.textContent = text && answer.classList.contains("show") && answer.textContent!.includes(text.trim()) ? "" : text;
    note.dataset.kind = kind;
  };
  // "Only the logo" (overlay.replies off) means no reply text here either; the status note stays.
  const logoOnly = () => app?.settings.overlay.replies === false;
  const clearAnswer = () => {
    answer.textContent = "";
    answer.classList.remove("show");
  };

  async function submit() {
    const text = input.value.trim();
    if (!text) return;
    // "run X with <private text>" is never kept: the routine's text stays out of every history (review 6, #20).
    if (!/^(run|replay|do) .+ with /i.test(text)) past = [text, ...past.filter((p) => p !== text)].slice(0, 50);
    back = -1;
    input.value = "";
    localStorage.removeItem(DRAFT);
    if (running) {
      waiting++;
      sync();
      await invoke("ask", { text }).catch((e) => {
        waiting = Math.max(0, waiting - 1);
        say(e instanceof Error ? e.message : String(e), "err");
      });
      sync();
      return;
    }
    clearAnswer();
    say("");
    running = "pending";
    sync();
    try {
      await invoke("ask", { text });
    } catch (e) {
      say(e instanceof Error ? e.message : String(e), "err");
    } finally {
      if (running === "pending") running = null;
      sync();
    }
  }

  input.addEventListener("input", () => {
    back = -1;
    localStorage.setItem(DRAFT, input.value);
    sync();
  });
  input.addEventListener("keydown", (e) => {
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      void submit();
    } else if (e.key === "ArrowUp" && past.length && (input.value === "" || back >= 0)) {
      e.preventDefault();
      back = Math.min(back + 1, past.length - 1);
      input.value = past[back];
    } else if (e.key === "ArrowDown" && back >= 0) {
      e.preventDefault();
      back--;
      input.value = back >= 0 ? past[back] : (localStorage.getItem(DRAFT) ?? "");
    }
    sync();
  });
  addEventListener("keydown", (e) => {
    // Escape also silences a reply being read aloud.
    if (e.key === "Escape") {
      void invoke("hush").catch(() => {});
      void close();
    }
  });
  send.addEventListener("click", () => void submit());
  // "What can I say?" lives in the main window; the bar hides so the list is in front.
  $("#say").addEventListener("click", () => void invoke("open_main", { page: "say" }).then(close, (e) => say(e.message, "err")));
  stop.addEventListener("click", () => void invoke("stop").catch((e) => say(e.message, "err")));
  const press = (ev: "down" | "up") => {
    const next = micStep(app?.settings.voice.mode ?? "hold", ev, talking);
    if (next === null) return;
    talking = next;
    sync();
    void invoke("talk", { down: talking }).catch((e) => say(e.message, "err"));
  };
  const micKey = (e: KeyboardEvent) => e.key === " " || e.key === "Enter";
  mic.addEventListener("pointerdown", () => press("down"));
  mic.addEventListener("pointerup", () => press("up"));
  mic.addEventListener("pointerleave", () => press("up"));
  mic.addEventListener("keydown", (e) => micKey(e) && !e.repeat && (e.preventDefault(), press("down")));
  mic.addEventListener("keyup", (e) => micKey(e) && press("up"));
  modes.addEventListener("click", async (e) => {
    const b = (e.target as HTMLElement).closest("button");
    if (!b) return;
    await invoke("set", { path: "control.mode", value: b.dataset.v }).catch((x) => say(x.message, "err"));
  });

  const showMode = () => {
    document.documentElement.dataset.motion = app?.settings.motion ?? "full"; // "Animation: Off" stills the bar too
    const m = app?.settings.control.mode ?? "guide";
    modes.querySelectorAll("button").forEach((b) => b.setAttribute("aria-pressed", String(b.dataset.v === m)));
    modes.style.setProperty("--i", String(["ask", "guide", "act"].indexOf(m)));
  };

  listen("state", (s) => {
    app = s;
    if (logoOnly()) clearAnswer();
    showMode();
    sync();
  });
  // The running task as a small timeline: each step slides in, the one before gets its tick,
  // and a finished task folds into one receipt line.
  let taskId = "", fold = 0, proof: Proof = {};
  // The target lock: which window (a browser's tab) the running task works in.
  const lock = document.createElement("div");
  lock.className = "lock";
  steps.before(lock);
  listen("target", (t) => {
    if (t.id === running) lock.textContent = tr("Working in: {name}", { name: t.title });
  });
  listen("task", (t) => {
    running = t.status === "running" || t.status === "waiting" ? t.id : null;
    if (!running || t.id !== taskId) lock.textContent = ""; // ended, or another task
    proof = addProof(t.id === taskId ? proof : {}, t); // only the shown task's proof: the bar lives all day
    if (t.id !== taskId) {
      if (taskId && waiting) waiting--; // the next waiting request has started
      taskId = t.id;
      steps.textContent = "";
      steps.classList.remove("folded");
    }
    if (t.waiting !== undefined) waiting = t.waiting; // the app's own count wins over ours
    clearTimeout(fold);
    const items = steps.children;
    if (running && t.step >= 1) {
      while (items.length < t.step) {
        const li = document.createElement("li");
        li.innerHTML = `<span class="m"></span><span class="t">${tr("Step {n}", { n: items.length + 1 })}</span>`; // until its words arrive
        steps.append(li);
      }
      items[t.step - 1].querySelector(".t")!.textContent = said(t.detail);
    }
    const marks = stepMarks(t, items.length, proof[t.id]);
    [...items].forEach((li, i) => (li.className = marks[i]));
    if (t.status === "done") {
      say(doneLine(t, marks), "ok");
      fold = window.setTimeout(() => steps.classList.add("folded"), 900);
    } else if (t.status === "failed") {
      say(t.checks?.length ? checkLine(t.checks) : t.detail, taskPill(t)[0] === "plain" ? "" : "err"); // Unknown: "Please check", not an error
      note.textContent ||= taskPill(t)[1]; // the reason is the answer already: the word Home and History have for it
    } else if (t.status === "stopped" || t.outcome === "Canceled") say(tr("Stopped."));
    else say("");
    sync();
  });
  listen("reply", (r) => {
    if (logoOnly()) return;
    if (r.id !== replyId) replyId = r.id;
    answer.textContent = replied(r);
    answer.classList.add("show");
  });
  listen("card", (c) => {
    const el = document.createElement("div");
    el.className = "cardx";
    const b = document.createElement("b"), p = document.createElement("p"), sm = document.createElement("small"), x = document.createElement("button");
    b.textContent = c.title;
    p.textContent = c.text;
    sm.textContent = tr("An agent says it finished. Its word is not proof.");
    x.textContent = "✕";
    x.setAttribute("aria-label", tr("Dismiss"));
    x.onclick = () => el.remove();
    el.append(b, p, sm, x);
    cards.prepend(el);
    while (cards.children.length > 2) cards.lastElementChild!.remove();
  });
  listen("mood", (m) => {
    talking = m.mood === "listening";
    sync();
  });
  invoke("state").then((s) => {
    app = s;
    showMode();
  });
  onLang(() => (words(), sync(), fit()));
  void listening().then(() => invoke("page_ready")).catch(() => {}); // what runs already
  addEventListener("focus", open);
  sync();
  open();
  if (early) input.setSelectionRange(early.length, early.length); // the next letter goes on after it
}
