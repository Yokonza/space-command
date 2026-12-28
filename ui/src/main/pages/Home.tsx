import { useCallback, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { AnimatePresence, motion } from "motion/react";
import { invoke, listen, type HistoryItem, type Usage } from "../../shared/api";
import { useApp, useDates, useKept, useMotionLevel, useSpring } from "../../shared/store";
import { Icon, hoverable } from "../../shared/icons";
import { Button, Pill, Popover, Progress, Segmented, Tip, useToast } from "../../shared/ui";
import { useLive } from "../live";
import { connectors, downloads } from "../catalog";
import { doneLine, endPoints, taskPill } from "../../shared/steps";
import { stage } from "../horizon/stage";
import { Flight, Trail, useSteps } from "../horizon/Flight";
import { along, counted, point, way } from "../horizon/course";
import { EndPill, ReceiptSheet } from "./Work";
import { setupSteps, type Page, type Tab } from "../App";
import { micLabel, micStep } from "../../shared/mic";
import { SaySheet } from "../Say";
import "./pages.css";
import { num, pct, said, t as tr, usd } from "../../lang";

const EXAMPLES: Record<string, string[]> = { // shown through t()
  everyday: ["Open YouTube", "What is taking space on my disk?", "Turn on night light"],
  guide: ["Show me where the export button is", "How do I turn on dark mode in Word?", "Point at the setting for night light"],
  coding: ["Explain this failing test", "Find where the login error comes from", "Run the tests and show me what broke"],
};

const name1 = (id: string) => (connectors.some((c) => c.id === id) ? tr(connectors.find((c) => c.id === id)!.name) : undefined) ?? downloads.find((d) => d.id === id)?.name;
/** "claude-code:haiku" reads "Claude Code (haiku)". */
export const nameOf = (id: string | null) => {
  if (!id) return null;
  if (/^[a-z]:\\/i.test(id)) return id.split("\\").filter(Boolean).pop()!; // the person's own voice: its folder's name
  const conn = name1(id.split(":")[0]);
  const rest = id.slice(id.indexOf(":") + 1);
  if (name1(id)) return name1(id)!;
  // A model run here or by Ollama ("this-pc:qwen3.5-4b", "ollama:qwen3.5:4b") reads as the model, never as the id.
  if (/^(this-pc|ollama):/.test(id)) return name1(rest) ?? downloads.find((d) => d.ollama === rest)?.name ?? plain(rest);
  return id.includes(":") && conn ? `${conn} (${rest})` : downloads.find((d) => d.ollama === id)?.name ?? plain(id);
};
/** "whisper-small" reads "Whisper small": a name we do not know is still never shown as an id. */
const plain = (id: string) => (id.charAt(0).toUpperCase() + id.slice(1)).replace(/[-_]+/g, " ").replace(/\.gguf$/i, "");

export function profileLine(roles: Record<string, string | null>, screen: string) {
  const hear = nameOf(roles.hear);
  const brain = nameOf(roles.brain);
  const speak = nameOf(roles.speak);
  return [hear ? tr("{name} hears you.", { name: hear }) : tr("Typing only."), brain ? tr("{name} answers.", { name: brain }) : tr("No AI chosen yet."), speak ? tr("{name} reads aloud.", { name: speak }) : tr("Replies on screen."), screen === "never" ? tr("Screen access is off.") : screen === "window" ? tr("It sees one window.") : tr("It sees the whole screen.")].join(" ");
}

function greeting() {
  const h = new Date().getHours();
  return h < 5 ? tr("Still up") : h < 12 ? tr("Good morning") : h < 18 ? tr("Good afternoon") : tr("Good evening");
}

export const MODE_HINT: Record<string, string> = { ask: "Answers. Simple PC orders still run.", guide: "Shows you where to click. Simple PC orders still run.", act: "Does it for you." }; // shown through t()

const closed = new Set<string>(); // ended tasks the person has put away, for as long as the window lives

/** `size`: the window. `away`: something lies over Home, and the ship is there. */
export default function Home({ go, say, setSay, size: [W, H], away }: { go: (p: Page, tab?: Tab) => void; say: boolean; setSay: (on: boolean) => void; size: [number, number]; away: boolean }) {
  const { app, set } = useApp();
  const dt = useDates();
  const live = useLive();
  const [gone, setGone] = useState<number[]>([]);
  // Setup goes on while the AI downloads, so Home says what is coming instead of "No AI chosen yet".
  const coming = downloads.find((d) => d.role === "brain" && ["downloading", "installing"].includes(app.downloads[d.id]?.status));
  const dl = coming && app.downloads[coming.id];
  const toast = useToast();
  const [text, setText] = useKept("sc.home.draft");
  const [talking, setTalking] = useState(false);
  const [recent, setRecent] = useState<HistoryItem[]>([]);
  const [usage, setUsage] = useState<Usage | null>(null);
  const [receipt, setReceipt] = useState<string | null>(null);
  const input = useRef<HTMLTextAreaElement>(null);
  const sheet = useSpring("sheet");
  const full = useMotionLevel() === "full";
  let use = "everyday";
  try {
    use = localStorage.getItem("sc.use") ?? "everyday";
  } catch {
    /* storage blocked */
  }
  const [, again] = useState(0);
  const task = closed.has(live.tasks[0]?.id) ? undefined : live.tasks[0];
  const reply = task && live.reply?.id === task.id && live.reply.text ? live.reply : null;
  const asks = task && (task.status === "waiting" || (task.status === "running" && live.asking)) ? (live.asking?.title ?? said(task.detail)) : null;
  // A flight while it works; the answer as soon as its words come; a question when it needs a yes.
  const show = !task ? "hello" : asks ? "ask" : task.status === "running" && !reply ? "fly" : "end";
  const flown = useSteps(task), { list, marks } = show === "end" ? endPoints(task!, flown.list, flown.marks) : flown;
  const course = useRef({ id: "", known: false });
  if (task && course.current.id !== task.id) course.current = { id: task.id, known: false };
  if (task?.status === "running") course.current.known = counted(task.step, task.steps, course.current.known);
  const known = course.current.known;

  // Words too long for the AI in use come back into the box, never lost (r36c).
  useEffect(() => listen("keep_text", (k) => setText((now) => now || k.text)), []);

  useEffect(() => listen("forgotten", () => setRecent([])), []);
  useEffect(() => {
    invoke("history", { query: "" }).then((h) => setRecent(h.slice(0, 4)));
    invoke("usage").then(setUsage);
  }, [task?.status]);

  // The room between the words above and the box below belongs to the ship.
  const berth = useRef<HTMLDivElement>(null);
  const [room, setRoom] = useState([0, 0]);
  useLayoutEffect(() => {
    const el = berth.current!;
    const measure = () => setRoom([el.offsetTop, el.offsetTop + el.offsetHeight]);
    const seen = new ResizeObserver(measure);
    seen.observe(el);
    seen.observe(el.parentElement!);
    measure();
    return () => seen.disconnect();
  }, []);
  const [top, bottom] = room, high = bottom - top;
  // A note (Undo) lies here too, below the ship: never on the words above or the answer below.
  useLayoutEffect(() => {
    if (away || app.first_run) return; // something lies over this page
    const css = document.documentElement.style;
    css.setProperty("--notes", high < 44 ? "3px auto" : `auto ${H - bottom + 4}px`); // no room: in the title bar
    return () => void css.removeProperty("--notes");
  }, [H, high, bottom, away, app.first_run]);
  const ship = Math.min(show === "hello" ? 240 : show === "fly" ? 128 : 176, high * (show === "fly" ? 0.46 : 0.98));
  const curve = way(W, top, bottom, ship, document.documentElement.dir === "rtl");
  const u = show === "fly" ? along(Math.max(task!.step, 1), task!.steps, known) : 0.5;
  useEffect(() => {
    if (away || app.first_run || !high) return;
    const [x, y] = show === "fly" ? point(curve, u) : [W / 2, top + high * 0.45];
    if (H > 0 && H <= 420 && show !== "fly") stage.place(W * 0.42, 24, 40); // the title bar has room, the page has none
    else stage.place(x, show === "fly" ? y - ship * 0.46 : y, ship, show === "fly" ? 20 : 46);
    stage.speed(show === "fly" ? 1.1 : 0.12);
  }, [show, u, W, H, top, bottom, away, app.first_run]);

  // How it ended shows on the ship: worried, confused, and happy only for what was checked.
  const over = show === "end" && task!.status !== "running" ? task! : null, bad = over && ["bad", "warn"].includes(taskPill(over)[0]);
  const checked = marks.length > 0 && marks.every((m) => m === "ok");
  const look = !over ? null : bad ? "worried" : over.outcome === "Unknown" || taskPill(over)[1] === tr("Check it") ? "confused" : over.status === "asked" ? "curious" : over.status === "done" && checked ? "happy" : "idle";
  useEffect(() => (stage.ended(look), () => stage.ended(null)), [look, task?.id]);

  // Paused, only a stop goes through: it takes back a shutdown that waits (`takes_back` in early.rs).
  const held = app.paused && !/^(stop( it| that| stop)?|cancel|never ?mind)[.!?]*$/i.test(text.trim());
  const send = async () => {
    const t = text.trim();
    if (!t || held) return;
    setText("");
    try {
      await invoke("ask", { text: t });
    } catch (e) {
      setText((now) => now || t); // the request did not start: give the words back
      toast((e as Error).message, "error");
    }
  };
  const mode = app.settings.voice.mode;
  const press = (ev: "down" | "up") => {
    const down = micStep(mode, ev, talking);
    if (down === null) return;
    setTalking(down);
    invoke("talk", { down }).catch((e) => toast(e.message, "error"));
  };

  const box = (words: string) => (setText(words), requestAnimationFrame(() => input.current?.focus()));
  const wide = !W || (W >= 1180 && H >= 640), low = H > 0 && H < 600;
  const steps = setupSteps(app), left = steps.filter((x) => !x.done).length;
  const next = task && task.status !== "running" ? live.reply?.id === task.id && live.reply.next : null;
  const follow = (action: string) => (action === "rows_again" ? invoke("rows_again") : action === "again" ? invoke("ask", { text: "try again" }) : Promise.resolve(void (location.hash = action))).catch((e) => toast(e.message, "error"));
  const word = task && taskPill(task);
  const line = task ? (task.status === "failed" || task.outcome === "Unknown" ? said(task.detail) : task.status === "asked" ? "" : doneLine(task, marks)) : "";
  const text1 = reply?.text ?? line;
  const long = text1.length > (low ? 90 : 260) || text1.includes("\n"); // long words scroll, so a low window never lays them under the buttons

  const setup = left > 0 && (
    <section className="wing-p" aria-label={tr("Finish setting up")}>
      <h2 className="h2">{tr("Finish setting up")}</h2>
      {steps.map((x) => (
        <motion.button key={x.label} className={`setup-i ${x.done ? "done" : ""}`} {...hoverable} onClick={() => go(x.page, x.tab)}>
          <span className="setup-c">{x.done && <Icon name="check" size={12} />}</span>
          <span>{x.label}</span>
          {x.done && <span className="sr-only">, {tr("Done")}</span>}
        </motion.button>
      ))}
    </section>
  );
  const recents = (
    <section className="wing-p">
      <div className="sec-h">
        <h2 className="h2">{tr("Recent")}</h2>
        <Button kind="ghost" size="sm" onClick={() => go("activity")}>
          {tr("All history")}
        </Button>
      </div>
      {!recent.length && <p className="small">{tr("Nothing yet. What you ask shows here.")}</p>}
      {recent.map((h) => (
        <button key={h.id} className="recent-i" title={h.text} onClick={() => setReceipt(h.id)}>
          <span className="recent-t">{h.text}</span>
          <span className="small">{`${new Date(h.when).toDateString() === new Date().toDateString() ? dt.time(h.when) : dt.date(h.when)}, ${tr("{n} s", { n: num(h.ms / 1000, 1) })}`}</span>
          <EndPill of={h} />
        </button>
      ))}
    </section>
  );
  const today = (
    <>
      <section className="wing-p">
        <h2 className="h2">{tr("Today")}</h2>
        <div className="stats">
          <div>
            <span className="num">{num(usage?.days.at(-1)?.tasks ?? 0)}</span>
            <span>{tr("task|tasks", { n: usage?.days.at(-1)?.tasks ?? 0 })}</span>
          </div>
          <div>
            <span className="num">{usd(usage?.today_usd ?? 0)}</span>
            <span>{tr("of {money}", { money: usd(app.settings.limits.daily_usd) })}</span>
          </div>
        </div>
        <Progress value={usage ? Math.min(1, usage.today_usd / app.settings.limits.daily_usd) : 0} label={tr("Spent today")} />
      </section>
      <section className="wing-p">
        <h2 className="h2">{tr("Your setup")}</h2>
        <div className="kv">
          {(["brain", "hear", "speak"] as const).map((r) => (
            <div key={r}>
              <span>{r === "brain" ? tr("Thinks") : r === "hear" ? tr("Hears") : tr("Speaks")}</span>
              <b title={nameOf(app.roles[r]) ?? undefined}>{nameOf(app.roles[r]) ?? tr("Not set")}</b>
            </div>
          ))}
          <div>
            <span>{tr("Sees")}</span>
            <b>{{ never: tr("Nothing"), window: tr("One window"), screen: tr("Whole screen") }[app.settings.privacy.send_screen]}</b>
          </div>
        </div>
        <div className="row-btns">
          {(["model", "voice"] as const).map((t) => (
            <Button key={t} size="sm" onClick={() => (go("connections", t), requestAnimationFrame(() => document.querySelector<HTMLElement>("main.content")?.focus()))}>
              {t === "model" ? tr("Change AI") : tr("Change voice")}
            </Button>
          ))}
        </div>
      </section>
    </>
  );

  const rise = { type: "spring", stiffness: 210, damping: 27, mass: 0.9 } as const;
  const come = full ? { initial: { opacity: 0, y: 18, filter: "blur(10px)" }, animate: { opacity: 1, y: 0, filter: "blur(0px)", transition: rise }, exit: { opacity: 0, y: -18, filter: "blur(8px)", transition: { duration: 0.2 } } } : { initial: { opacity: 0 }, animate: { opacity: 1 }, exit: { opacity: 0, transition: { duration: 0.1 } } };
  return (
    <motion.div className={`home at-${show}`} initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0, transition: { duration: 0.12 } }}>
      <div className="home-top">
        <AnimatePresence mode="popLayout" initial={false}>
          {task ? (
            <motion.div key={task.id} {...come}>
              <p className="request">{task.title}</p>
              {show === "fly" && !low && <p className="sub stop-hint">{tr("You can stop at any time.")}</p>}
            </motion.div>
          ) : (
            <motion.div key="hello" className="hello" {...come}>
              <h1 className="h1">{greeting()}</h1>
              <p className="sub">{tr("Say it or type it. You see each step.")}</p>
            </motion.div>
          )}
        </AnimatePresence>
      </div>
      <div className="berth" ref={berth} />
      <AnimatePresence>{show === "fly" && high > 0 && <Flight key={task!.id} task={task!} w={curve} W={W} H={H} known={known} />}</AnimatePresence>
      <div className="home-mid" aria-live="polite">
        {show === "ask" && (
          <motion.section key="ask" className="answer glass" {...come}>
            <Pill tone="warn">{tr("Needs your answer")}</Pill>
            <p className="answer-t mid">{asks}</p>
            <p className="answer-s">{tr("Answer in the window on your screen. It shows the exact step. No answer within 60 seconds means no.")}</p>
            <Button kind="danger" icon="stop" onClick={() => invoke("stop").catch((e) => toast(e.message, "error"))}>
              {tr("Stop this task")}
            </Button>
          </motion.section>
        )}
        {show === "end" && (
          <motion.section key={`end${task!.id}`} className={`answer glass is-end ${task!.status}`} {...come}>
            <div className={long ? "answer-x" : undefined} tabIndex={long ? 0 : undefined}>
              <p className={`answer-t ${long ? "long" : text1.length > 90 ? "mid" : ""}`}>
                {text1}
                {reply && !reply.done && <span className="caret" />}
              </p>
            </div>
            {task!.status !== "running" && (
              <>
                <div className="answer-e">
                  <Pill tone={word![0]}>{word![1]}</Pill>
                  {marks.length > 0 && <Trail marks={marks} list={list} />}
                  {reply && line && line !== text1 && ![tr("Done."), tr("Answered."), tr("Stopped.")].includes(line) && <span>{line}</span>}
                </div>
                <div className="answer-b">
                  {next && (
                    <Button kind="primary" onClick={() => follow(next.action)}>
                      {said(next.button)}
                    </Button>
                  )}
                  <Button icon="receipt" onClick={() => setReceipt(task!.id)}>
                    {tr("Receipt")}
                  </Button>
                  <Button icon="close" onClick={() => (closed.add(task!.id), again((n) => n + 1), input.current?.focus())}>
                    {tr("Close")}
                  </Button>
                </div>
              </>
            )}
          </motion.section>
        )}
      </div>

      <div className="deck">
        {app.paused && (
          <div className="note-l glass" role="status">
            <Icon name="pause" size={18} />
            <span>{tr("Paused. It will not act, listen or send until you resume.")}</span>
            <Button size="sm" onClick={() => invoke("pause", { on: false }).catch((e) => toast(e.message, "error"))}>
              {tr("Resume")}
            </Button>
          </div>
        )}
        {!app.roles.brain && !app.paused && !app.first_run && !(show === "end" && (low || (next && next.action === "connections/model"))) && ( // a low window: the answer needs the room; and its card may have the same button
          <div className="note-l glass" role={coming ? undefined : "status"}>
            <Icon name={coming ? "download" : "model"} size={18} />
            {coming ? (
              <>
                <span>
                  {tr("Downloading {name}", { name: coming.name })}
                  {!!dl?.total && ` · ${pct(dl.done / dl.total)}`}
                </span>
                <Progress value={dl?.total ? dl.done / dl.total : null} label={tr("Downloading {name}", { name: coming.name })} />
              </>
            ) : (
              <>
                <span>{tr('No AI chosen yet. Simple orders like "Open Notepad" work already.')}</span>
                <Button kind="primary" size="sm" onClick={() => go("connections", "model")}>
                  {tr("Choose an AI")}
                </Button>
              </>
            )}
          </div>
        )}
        <AnimatePresence initial={false}>
          {live.cards
            .filter((c) => !gone.includes(c.at))
            .slice(0, low ? 1 : 3)
            .map((c) => (
              <motion.section key={c.at} layout className="note-l agent-card glass" initial={{ opacity: 0, y: 10 }} animate={{ opacity: 1, y: 0, transition: sheet }} exit={{ opacity: 0, transition: { duration: 0.15 } }}>
                <Icon name="agents" size={18} />
                <div className="agent-b">
                  <div className="now-t">{c.title}</div>
                  <p className="agent-x">{c.text}</p>
                  <div className="small">{tr("An agent says it finished. Its word is not proof: check the result yourself.")}</div>
                </div>
                <Button kind="ghost" size="sm" icon="close" aria-label={tr("Dismiss")} onClick={() => setGone((g) => [...g, c.at])} />
              </motion.section>
            ))}
        </AnimatePresence>
        <div className={`composer glass ${talking ? "on" : ""}`}>
          <textarea
            ref={input}
            aria-label={tr("Ask Space Command")}
            placeholder={tr("What should I do?")}
            rows={1}
            value={text}
            onChange={(e) => setText(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !e.shiftKey) {
                e.preventDefault();
                send();
              }
            }}
          />
          <div className="composer-bar">
            <Segmented
              label={tr("How it helps")}
              value={app.settings.control.mode}
              onChange={(v) => set("control.mode", v)}
              options={[
                { value: "ask", label: tr("Ask") },
                { value: "guide", label: tr("Guide") },
                { value: "act", label: tr("Act") },
              ]}
            />
            <span className="composer-hint" title={tr(MODE_HINT[app.settings.control.mode])}>
              {tr(MODE_HINT[app.settings.control.mode])}
            </span>
            {task?.status === "running" && (
              <Button icon="stop" onClick={() => invoke("stop").catch((e) => toast(e.message, "error"))}>
                {tr("Stop")}
              </Button>
            )}
            <Tip text={talking ? (mode === "hold" ? tr("Listening. Let go to stop") : tr("Listening. Press to stop")) : micLabel(mode, false)}>
              <motion.button
                className={`btn btn-icon mic ${talking ? "on" : ""}`}
                aria-label={micLabel(mode, talking)}
                aria-pressed={talking}
                {...hoverable}
                whileTap={{ scale: 0.94 }}
                onPointerDown={() => press("down")}
                onPointerUp={() => press("up")}
                onPointerLeave={() => press("up")}
                onKeyDown={(e) => (e.key === " " || e.key === "Enter") && !e.repeat && (e.preventDefault(), press("down"))}
                onKeyUp={(e) => (e.key === " " || e.key === "Enter") && press("up")}
              >
                <Icon name="mic" size={20} />
              </motion.button>
            </Tip>
            <Button kind="primary" icon="send" aria-label={held ? tr("Send (paused)") : tr("Send")} onClick={send} disabled={!text.trim() || held} />
          </div>
        </div>
        {(!task || (!wide && H > 720 && show === "end")) && (
          <div className="chips">
            {!task &&
              !low &&
              (EXAMPLES[use] ?? EXAMPLES.everyday)
                .map((s) => tr(s))
                .map((x) => (
                  <motion.button key={x} className="chip glass" {...hoverable} whileTap={{ scale: 0.97 }} onClick={() => box(x)}>
                    {x}
                  </motion.button>
                ))}
            {!task && (
              <motion.button className="chip glass" {...hoverable} whileTap={{ scale: 0.97 }} onClick={() => setSay(true)}>
                <Icon name="help" size={16} /> {tr("What can I say?")}
              </motion.button>
            )}
            {!wide && (
              <>
                {setup && <Wing label={tr("Finish setting up")}>{setup}</Wing>}
                <Wing label={tr("Recent")}>{recents}</Wing>
                <Wing label={tr("Today")}>{today}</Wing>
              </>
            )}
          </div>
        )}
      </div>

      {wide && (
        <>
          <aside className="wing glass left" inert={show === "fly" || undefined}>
            {setup}
            {recents}
          </aside>
          <aside className="wing glass right" inert={show === "fly" || undefined}>
            {today}
          </aside>
        </>
      )}
      <ReceiptSheet task={receipt} onClose={() => setReceipt(null)} />
      <SaySheet
        open={say}
        onClose={() => setSay(false)}
        onTry={(t, edit) => {
          if (edit) return box(t);
          invoke("ask", { text: t }).catch((e) => toast((e as Error).message, "error"));
        }}
      />
    </motion.div>
  );
}

/** A wing in a small window: a pill that opens the same content. */
function Wing({ label, children }: { label: string; children: ReactNode }) {
  const [open, setOpen] = useState(false);
  const btn = useRef<HTMLButtonElement>(null);
  const close = useCallback(() => setOpen(false), []);
  return (
    <>
      <button ref={btn} className="chip glass" aria-haspopup="dialog" aria-expanded={open} onClick={() => setOpen((o) => !o)}>
        {label} <Icon name="chevronDown" size={14} />
      </button>
      <Popover anchor={btn} open={open} onClose={close} label={label} role="dialog" place="above" width={300}>
        <div className="wing-b">{children}</div>
      </Popover>
    </>
  );
}
