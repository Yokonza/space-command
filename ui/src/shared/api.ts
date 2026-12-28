// Typed bridge to the app (docs/CONTRACT.md). Inside Tauri it calls the real commands;
// in a normal browser a complete fake runs instead, so the whole UI works without the app.

import { version } from "../../package.json";
import { connectors } from "../catalog/connectors";
import { downloads } from "../catalog/downloads";

export type Status = "ready" | "installed" | "limited" | "setup" | "offline" | "reconnect" | "testing";
export type Role = "brain" | "vision" | "hear" | "speak" | "code";

export interface Settings {
  look: { theme: "system" | "light" | "dark" | "purple"; glass: boolean; glass_strength: number; accent: string; scale: number; font: string; density: "cosy" | "compact" };
  overlay: { replies: boolean; background: "none" | "glass" | "dark"; text_size: number; font: string; weight: number; color: "auto" | "light" | "dark"; animation: "soft" | "fade" | "type" | "blur" | "none"; lines: number; character_size: number; expressive: "full" | "gentle" | "still"; x: number; y: number; glow: boolean; glow_color: string; voice_lines: boolean; hide_when_idle: boolean };
  voice: { mic: string | null; mode: "hold" | "toggle" | "hands_free"; language: string; speak_replies: boolean; speak_typed: boolean; speed: number; volume: number; terms: string[]; keep_every_word: boolean; wake_word: boolean; wake_phrases: string[]; live: "" | "openai-live" | "gemini-live" };
  keys: { talk: string; bar: string; stop: string; pause: string; show: string; dictate: string };
  control: { mode: "ask" | "guide" | "act"; trust: "serious" | "each_app" | "always"; access: "standard" | "full"; takeover: boolean; others_input: boolean; blocked: string[]; max_steps: number; max_replies: number };
  motion: "full" | "gentle" | "off";
  general: { start_with_windows: boolean; notifications: boolean; sounds: boolean; keep_history_days: number; light: "auto" | "on" | "off"; keep_ready?: "auto" | "on" | "off"; wake_for_tasks?: boolean; auto_update?: boolean };
  web: { own_edge: boolean };
  limits: { daily_usd: number; task_usd: number };
  privacy: { device_only: boolean; send_screen: "never" | "window" | "screen"; show_in_capture: boolean; folders: string[]; always: string[]; never: string[] };
  memory: { vault: string | null; folders: string[] };
}

export interface Download { done: number; total: number; status: "downloading" | "installing" | "ready" | "failed"; message?: string }

export interface AppState {
  version: string; paused: boolean; hidden: boolean; controlling: boolean; first_run: boolean;
  /** Windows regional format, such as "en-GB". Empty outside the app. */
  locale?: string;
  roles: Record<Role, string | null>;
  connections: Record<string, { status: Status; message: string; tested?: string; account?: string }>;
  downloads: Record<string, Download>;
  settings: Settings;
}

// Result shapes the contract leaves open. Proposed in REPORT.md.
export type Outcome = "Explained" | "Applied" | "Verified" | "Partial" | "Canceled" | "Unknown" | "Asked";
export interface HistoryItem { id: string; text: string; when: string; outcome: Outcome; ms: number; usd: number; /** The receipt's list, for the word. */ checks?: Check[] }
/** One effect the request asked for, what was seen, and whether it was checked (the receipt's list). */
export interface Check { effect: string; seen: string; status: "checked" | "not_checked" | "failed" | "not_done" }
export interface Receipt { task: string; title: string; outcome: Outcome; steps: { text: string; outcome: Outcome; ms: number }[]; usd: number; ms: number; /** When each stage happened, in ms since the request was heard. */ trace?: [string, number][]; checks?: Check[] }
/** "Show me once": the steps as plain lines, each typed text in order, and what was not recorded. */
export interface Recorded { steps: string[]; fields: string[]; left_out: string[] }
export interface Routine { name: string; steps: number; schedule?: string; last_run?: string; /** A run that stopped before this step (from 1); it can go on from there. */ stopped?: { step: number; why: string; /** That step may already be done, and only the person can say. */ unsure?: boolean } | null; /** It asks for a text each time, so a table can fill it. */ asks?: boolean; /** Its last table is not finished: how many rows are left, and the row that may be done. */ rows?: { left: number; unsure: number | null; /** The row it stopped before, which can be left out. */ bad?: number | null } | null }
/** A table for a routine: `map` has the column of each field. */
export interface RowsLook { text: string; head: boolean; columns: { name: string; sample: string }[]; fields: string[]; map: (number | null)[]; rows: number; done: number; /** When the newest of them was done. */ last: string | null; /** The buttons and keys of every row. */ presses: string[] }
/** A routine's text: `value` null means it is asked each time the routine runs. */
export interface RoutineField { name: string; value: string | null }
export interface RoutineOpen { name: string; steps: string[]; fields: RoutineField[] }
export interface Note { id: string; text: string; source: string; date: string; heading?: string; /** Whom a saved fact is about: "you", "this project" or "this task". */ scope?: string }
export interface Usage { /** The middle time of the whole requests in History. */ usual_ms?: number | null; today_usd: number; month_usd: number; days: { date: string; usd: number; tasks: number }[]; speed: { stage: string; p50_ms: number; p95_ms: number }[]; /** Who got what, newest first (r33w). */ sent?: { when: string; line: string }[] }
/** `size` in bytes, when the server tells it (Ollama). */
export interface ModelInfo { id: string; name: string; size?: number }
export interface Mic { id: string; name: string }
export interface Reply { ok: boolean; message: string }

export interface Task { id: string; title: string; status: "running" | "waiting" | "done" | "asked" | "failed" | "stopped"; step: number; steps: number; detail: string; /** Hands proved this step. Absent when the app does not report proof. */ proven?: boolean; /** Requests in line behind this one, from any window or voice. */ waiting?: number; /** Final event only: Verified, Explained, Applied, Partial, Canceled or Unknown, as History stores it. */ outcome?: string; /** Final event only: the receipt's list. */ checks?: Check[] }

export interface Events {
  state: AppState;
  /** r36c: words the AI in use could not take, given back to the box. */
  keep_text: { text: string };
  mood: { mood: string; until_ms?: number };
  level: number;
  speak_level: number;
  card: { title: string; text: string };
  heard: { text: string; final: boolean };
  reply: { id: string; text: string; done: boolean; next?: { line: string; button: string; action: string } };
  task: Task;
  /** The window a running task is bound to, by its title (a browser's is its tab's). */
  target: { id: string; title: string };
  asking: { title: string } | null;
  /** `window`: the whole window it acts in; absent or null for a task over the whole screen. */
  control: { on: boolean; label: string; area: unknown; window?: unknown };
  /** Another window came to the front. */
  front: null;
  download: { id: string; done: number; total: number; status: Download["status"] };
  /** The columns of a table are asked for: the sheet in Work opens. */
  rows: null;
  numbers: { n: number; area: unknown }[] | null;
  /** Marks that explain: box, circle, underline, arrow or note, each with its place and a short label. */
  marks: { kind: string; area: unknown; text?: string }[] | null;
  /** The same for each screen the overlay is not on. */
  more_marks: MoreMarks;
  /** While an AI is asked: what goes where ("Window to Claude", "Stays on this PC"). */
  sending: { text: string } | null;
  /** r36o: what is said goes into the text box. `text`: why the words wait. */
  dictation: { on: boolean; text: string };
  guide: { area: unknown; pointer: unknown; label: string; i: number; of: number } | null;
  toast: { text: string; kind: "info" | "ok" | "warn" | "error" };
  /** What is being done now, and where on the screen. */
  activity: { kind: "thinking" | "typing" | "clicking" | "scrolling" | "reading" | "searching" | "opening" | "waiting" | "none"; at?: [number, number] | null };
  /** The person's mouse, in the overlay's CSS pixels. */
  pointer: [number, number];
  /** Each step of `ai_setup` as it begins. */
  "ai-setup": SetupStep;
  /** What the person's order just did and can be taken back, in Hands' words ("opened Calculator"). Null: used. */
  undo: { what: string; at: number } | null;
  /** The history was deleted; a task that runs goes on. */
  forgotten: null;
}

/** An AI on this PC: a coding tool with the person's own plan, or a local server. Model ids are the app's own; `model` is the one in use. */
/** `quick`: the model `ai_setup` takes when none is sent and none was chosen before, where that is not the program's own default. */
export interface FoundAI { id: string; name: string; kind: "account" | "local"; installed: boolean; state: AIState; models: { id: string; name: string; size?: number }[]; model?: string | null; quick?: string | null }
export type AIState = "running" | "ready" | "sign_in" | "stopped" | "missing";
export interface SetupStep { id: string; step: "find" | "start" | "sign_in" | "test" | "done"; say: string }
export interface SetupEnd {
  ok: boolean;
  state: AIState;
  say: string;
  /** What one click can do after a failure: "install", "sign_in", "download:<catalog id>", "open:<address>" or "". */
  can: string;
}

/** By the screen's number in Windows' list. */
export type MoreMarks = Record<string, { numbers?: Events["numbers"]; marks?: Events["marks"] }>;

/** A model `scan_models` found in a folder the person chose. `why`: it cannot be used, in one sentence. */
export type Found = { kind: "brain" | "hear" | "speak"; name: string; path: string; size: number; context: number | null; tools: boolean; mmproj: string | null; params: number | null; source: string; voice: string | null; why: string | null };

/** One line of "Check this PC"; a problem has one button: a page to open, or "again" to check again. */
export interface CheckLine { ok: boolean; line: string; button?: string; action?: string }

export interface Commands {
  state: [{}, AppState];
  set: [{ path: string; value: unknown }, void];
  ask: [{ text: string }, void];
  stop: [{}, void];
  pause: [{ on: boolean }, void];
  hide_character: [{ on: boolean }, void];
  /** The character's menu opened: the overlay gets the keyboard. Closed: the program that had it gets it back. */
  overlay_menu: [{ on: boolean }, void];
  talk: [{ down: boolean }, void];
  hush: [{}, void];
  connect: [{ id: string; fields: Record<string, string> }, Reply];
  fields: [{ id: string }, Record<string, string>];
  disconnect: [{ id: string }, void];
  test: [{ id: string }, Reply];
  models: [{ provider: string }, ModelInfo[]];
  download: [{ id: string }, void];
  cancel_download: [{ id: string }, void];
  delete_model: [{ id: string }, void];
  choose: [{ role: Role; id: string }, void];
  history: [{ query: string }, HistoryItem[]];
  receipt: [{ task: string }, Receipt];
  forget_history: [{}, void];
  /** The order setup tries first: Notepad only where there is no Calculator. */
  first_order: [{}, string];
  /** Takes back exactly what the `undo` event named; something newer is offered instead. */
  undo_offered: [{ what: string; at: number }, void];
  routines: [{}, Routine[]];
  run_routine: [{ name: string }, void];
  continue_routine: [{ name: string; /** The step the person chose after an unsure one. */ from?: number }, void];
  /** `text`: a file's; without it, what is copied. */
  rows_look: [{ name: string; text?: string; head?: boolean; map?: (number | null)[] }, RowsLook];
  rows_start: [{ name: string; text: string; head: boolean; map: number[]; again: boolean }, void];
  /** The routine whose columns "run X for each row" asks for, once. */
  rows_asked: [Record<string, never>, string | null];
  row_choose: [{ name: string; done: boolean }, void];
  rows_go_on: [{ name: string }, void];
  rows_again: [Record<string, never>, void];
  rows_end: [{ name: string }, void];
  row_leave: [{ name: string }, void];
  try_routine: [{ name: string }, string];
  routine_open: [{ name: string }, RoutineOpen];
  routine_edit: [{ name: string; order: number[]; fields: (RoutineField | null)[] }, void];
  save_routine: [{ task: string; name: string; replace?: boolean }, void];
  delete_routine: [{ name: string }, void];
  record: [{ on: boolean }, Recorded | null];
  record_state: [{}, boolean];
  record_end: [{}, void];
  record_shown: [{}, Recorded | null];
  record_drop: [{}, void];
  save_recording: [{ name: string; fields: string[]; keep: boolean[]; replace?: boolean }, void];
  memory_list: [{ query: string }, Note[]];
  memory_save: [{ note: string }, void];
  memory_delete: [{ id: string }, void];
  mics: [{}, Mic[]];
  hardware: [{}, { ram_mb: number; gpu: string; vram_mb: number; cpu: string; threads: number }];
  /** Each "Never touch" entry with the open apps it covers now, and every open app to pick from. */
  never_touch: [{}, { covers: Record<string, string[]>; open: { program: string; name: string }[] }];
  /** Finds models already in the models folder; returns how many were new. */
  find_models: [{}, number];
  /** Links or copies the person's own voice model files from `folder`; one line on what was found. */
  import_models: [{ folder: string }, string];
  /** Looks through a folder for models (only reads). */
  scan_models: [{ folder: string }, Found[]];
  /** The AIs on this PC and what each still needs. */
  ai_found: [{}, FoundAI[]];
  /** Starts it, lets the person sign in, tests it and gives it the role; reports each step as `ai-setup`. */
  ai_setup: [{ id: string; model?: string; role: "brain" | "vision" }, SetupEnd];
  /** Installs it the official way; the page asks first. */
  install_agent: [{ id: string }, string];
  /** Uses a find: a brain model is run by Space Command itself, a voice is brought in. One line on what happened. */
  use_found: [{ found: Found }, string];
  models_folder: [{}, string];
  /** Returns one line on what was found there. */
  set_models_folder: [{ path: string }, string];
  open_models_folder: [{}, void];
  /** Windows' folder picker; null when the person cancels. */
  pick_folder: [{ start: string | null }, string | null];
  open_docs: [{ url: string }, void];
  more_marks_now: [Record<string, never>, MoreMarks];
  /** No number or mark is left on that screen. */
  marks_over: [{ screen: number }, void];
  /** The overlay's page hears every event now. */
  overlay_ready: [Record<string, never>, void];
  page_ready: [Record<string, never>, void];
  overlay_hot: [{ rect: [number, number, number, number] | null }, void];
  backdrop: [{ rect: [number, number, number, number] }, number[] | null];
  open_main: [{ page: string }, void];
  check_pc: [{}, CheckLine[]];
  /** Writes a text file for the person to read and shows it in its folder; sends nothing. Gives its path. */
  problem_report: [{}, string];
  /** r36n: looks for a new version now; one plain line about what it found. */
  check_updates: [{}, string];
  /** The new version that is ready to go in, and what is new in it (at most three lines). */
  /** `off`: why this build cannot look for updates. */
  update_ready: [{}, { version: string; notes: string[] } | { off: string } | null];
  /** Quits, puts the new version in and starts it. Fails with a plain reason while something runs. */
  update_now: [{}, void];
  open_bar: [{}, void];
  say: [{ text: string }, void];
  usage: [{}, Usage];
  copy: [{ text: string }, void];
  quit: [{}, void];
  /** Saves a font file (plain file name, its bytes) for every window. Returns its family name. */
  font_import: [{ name: string; data: number[] }, string];
  /** Every saved font. */
  fonts: [{}, { name: string; data: number[] }[]];
}

export const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export async function invoke<K extends keyof Commands>(cmd: K, args: Commands[K][0] = {} as Commands[K][0]): Promise<Commands[K][1]> {
  if (inTauri) {
    const core = await import("@tauri-apps/api/core");
    try {
      return await core.invoke<Commands[K][1]>(cmd, args as Record<string, unknown>);
    } catch (e) {
      throw new Error(typeof e === "string" ? e : "Something went wrong. Try again.");
    }
  }
  return fake.run(cmd, args) as Promise<Commands[K][1]>;
}

const heard: Promise<unknown>[] = [];
/** Every listen() so far is known to the app. */
export const listening = () => Promise.all(heard);
export function listen<K extends keyof Events>(event: K, cb: (payload: Events[K]) => void): () => void {
  if (inTauri) {
    let off: (() => void) | null = null;
    let dead = false;
    heard.push(import("@tauri-apps/api/event").then((ev) => ev.listen<Events[K]>(event, (e) => cb(e.payload))).then((u) => (dead ? u() : (off = u))));
    return () => {
      dead = true;
      off?.();
    };
  }
  return fake.on(event, cb);
}

/* ------------------------------------------------------------------ */
/* Fake app for the browser and tests                                 */
/* ------------------------------------------------------------------ */

export const defaults: Settings = {
  look: { theme: "system", glass: true, glass_strength: 0.6, accent: "#5751DC", scale: 1, font: "Geist", density: "cosy" },
  overlay: { replies: true, background: "none", text_size: 25, font: "Geist", weight: 600, color: "auto", animation: "soft", lines: 2, character_size: 64, expressive: "full", x: 0.5, y: 0.04, glow: true, glow_color: "#7C74FF", voice_lines: true, hide_when_idle: false },
  voice: { mic: null, mode: "hands_free", language: "en", speak_replies: true, speak_typed: false, speed: 1, volume: 0.8, terms: [], keep_every_word: false, wake_word: false, wake_phrases: ["Hey Space Command", "Hey Space"], live: "" },
  keys: { talk: "rightctrl", bar: "alt+shift+space", stop: "ctrl+alt+backspace", pause: "ctrl+alt+p", show: "ctrl+alt+s", dictate: "" },
  control: { mode: "act", trust: "serious", access: "full", takeover: true, others_input: false, blocked: [], max_steps: 60, max_replies: 30 },
  motion: "full",
  general: { start_with_windows: false, notifications: true, sounds: false, keep_history_days: 30, light: "auto", keep_ready: "auto", wake_for_tasks: false, auto_update: true },
  web: { own_edge: false },
  limits: { daily_usd: 2, task_usd: 0.5 },
  privacy: { device_only: false, send_screen: "window", show_in_capture: false, folders: [], always: [], never: [] },
  memory: { vault: null, folders: [] },
};

const clone = <T,>(v: T): T => (v === undefined ? v : JSON.parse(JSON.stringify(v)));
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
const KEY = "sc.fake.v1";
// The fixed phrases the app matches for self-editing (docs/CONTRACT.md). Only the sample mode uses this copy.
const SELF: [RegExp, string, unknown, string][] = [
  [/hide (your )?text background|no text background/i, "overlay.background", "none", "Text background is off."],
  [/(stay|be) (as )?only (a|the|your) logo/i, "overlay.replies", false, "Only the logo now."],
  [/(do not|don't) send (any )?(kind of )?texts? as repl/i, "overlay.replies", false, "No more text replies."],
];

function freshState(): AppState {
  return {
    version,
    paused: false,
    hidden: false,
    controlling: false,
    first_run: true,
    roles: { brain: null, vision: null, hear: null, speak: null, code: null },
    connections: {},
    downloads: {},
    settings: clone(defaults),
  };
}

function setPath(obj: Record<string, unknown>, path: string, value: unknown) {
  const parts = path.split(".");
  let o = obj;
  for (const p of parts.slice(0, -1)) {
    if (typeof o[p] !== "object" || o[p] === null) throw new Error(`Unknown setting: ${path}`);
    o = o[p] as Record<string, unknown>;
  }
  const last = parts[parts.length - 1];
  if (!(last in o)) throw new Error(`Unknown setting: ${path}`);
  o[last] = value;
}

const day = (n: number) => new Date(Date.now() - n * 86400000).toISOString();

const TAKEN_HERE = "ctrl+alt+space";
// Like the app: a download with an Ollama name is pulled by Ollama and fills a role as "ollama:<name>".
const ollamaOf = (id: string) => downloads.find((d) => d.id === id)?.ollama;
// Like the app: an Ollama download thinks on Ollama, a GGUF download is run by Space Command itself.
const roleValue = (id: string) => (ollamaOf(id) ? `ollama:${ollamaOf(id)}` : downloads.some((d) => d.id === id && d.files.some((f) => f.url.endsWith(".gguf"))) ? `this-pc:${id}` : id);
export function makeFake() {
  const subs = new Map<string, Set<(p: unknown) => void>>();
  let s: AppState = freshState();
  try {
    const saved = JSON.parse(localStorage.getItem(KEY) ?? "null");
    // Like the app: every saved value over its default, one by one, so nothing is ever missing.
    if (saved?.settings) {
      const got = saved.settings as Record<string, unknown>;
      const settings = Object.fromEntries(Object.entries(s.settings).map(([k, d]) => [k, d && typeof d === "object" && !Array.isArray(d) ? { ...d, ...(got[k] as object) } : (got[k] ?? d)]));
      s = { ...s, ...saved, settings: settings as unknown as Settings };
    }
  } catch {
    /* storage blocked: start fresh */
  }
  let history: HistoryItem[] = [
    { id: "t3", text: "Put the links to my design notes into today's brief", when: day(0), outcome: "Verified", ms: 8400, usd: 0.012 },
    { id: "t2", text: "What is using my disk space?", when: day(0), outcome: "Explained", ms: 2100, usd: 0.003 },
    { id: "t1", text: "Rename the screenshots on the desktop by date", when: day(1), outcome: "Partial", ms: 15600, usd: 0.02 },
  ];
  let recording = false;
  let shown: Recorded | null = null;
  let routines: Routine[] = [
    { name: "Morning brief", steps: 6, schedule: "Weekdays at 8:30", last_run: day(0) },
    { name: "Tidy downloads", steps: 4, last_run: day(3), stopped: { step: 3, why: "the window changed" }, asks: true },
  ];
  const opened: Record<string, RoutineOpen> = {
    "Tidy downloads": {
      name: "Tidy downloads",
      steps: ['Write [Folder] in "Search"', 'Press "Sort by date"', 'Write [Note] in "Body"', 'Press "Save note"'],
      fields: [{ name: "Folder", value: "Downloads" }, { name: "Note", value: null }],
    },
  };
  let notes: Note[] = [
    { id: "n1", text: "Prefers short answers and British spelling.", source: "Said in a request", date: day(2) },
    { id: "n2", text: "Design notes live in the vault folder Projects/Design.", source: "Obsidian: Home.md", date: day(5), heading: "Where things are" },
    { id: "n3", text: "Never send email without showing the full recipient first.", source: "Settings", date: day(9) },
  ];
  const timers = new Map<string, ReturnType<typeof setInterval>>();
  let modelsFolder = "C:\\Users\\you\\AppData\\Local\\SpaceCommand\\models";

  const emit = (ev: string, p: unknown) => subs.get(ev)?.forEach((cb) => cb(p));
  const changed = () => {
    try {
      localStorage.setItem(KEY, JSON.stringify({ settings: s.settings, first_run: s.first_run, roles: s.roles, connections: s.connections, downloads: s.downloads }));
    } catch {
      /* storage blocked: keep in memory */
    }
    emit("state", clone(s));
  };

  async function stream(id: string, text: string) {
    let out = "";
    for (const w of text.split(" ")) {
      await wait(45);
      out += (out ? " " : "") + w;
      emit("reply", { id, text: out, done: false });
    }
    emit("reply", { id, text: out, done: true });
  }

  async function runAsk(text: string) {
    const id = `t${Date.now()}`;
    const self = SELF.find(([re]) => re.test(text));
    if (self) {
      // Self-editing: the app matches these phrases in fixed code and changes the setting at once.
      setPath(s.settings as unknown as Record<string, unknown>, self[1], self[2]);
      changed();
      await stream(id, self[3]);
      return;
    }
    const title = text.length > 60 ? text.slice(0, 57) + "..." : text;
    emit("mood", { mood: "thinking" });
    emit("task", { id, title, status: "running", step: 1, steps: 3, detail: "Reading the request" });
    await wait(400);
    emit("task", { id, title, status: "running", step: 2, steps: 3, detail: "Looking at the screen" });
    await stream(id, "This is the sample mode, so nothing on your PC was touched. Connect an AI in Connections and I will do this for real.");
    emit("task", { id, title, status: "done", step: 3, steps: 3, detail: "Explained" });
    emit("mood", { mood: "idle" });
    history = [{ id, text, when: new Date().toISOString(), outcome: "Explained", ms: 1800, usd: 0 }, ...history];
    const opened = /^open (.+)/i.exec(text);
    if (opened) emit("undo", { what: `opened ${opened[1]}`, at: Math.floor(Date.now() / 1000) });
  }
  let queue: Promise<void> = Promise.resolve();
  const saved: Record<string, Record<string, string>> = {}; // non-secret fields, as the app keeps them
  let mic = 0;
  const fonts = new Map<string, number[]>();

  const handlers: { [K in keyof Commands]: (a: Commands[K][0]) => Promise<Commands[K][1]> | Commands[K][1] } = {
    state: () => clone(s),
    set: ({ path, value }) => {
      if (path === "first_run") s.first_run = Boolean(value);
      else setPath(s.settings as unknown as Record<string, unknown>, path, value);
      changed();
      // like this PC: another program holds Ctrl+Alt+Space, and the app says so
      if (path.startsWith("keys.") && value === TAKEN_HERE) emit("toast", { text: `Another program already uses ${TAKEN_HERE}. Choose another shortcut in Settings.`, kind: "warn" });
    },
    // Requests run one at a time, in order, like the app.
    ask: ({ text }) => (queue = queue.then(() => runAsk(text), () => runAsk(text))),
    stop: () => {
      emit("toast", { text: "Stopped.", kind: "info" });
    },
    pause: ({ on }) => {
      s.paused = on;
      changed();
    },
    overlay_menu: () => {},
    hide_character: ({ on }) => {
      s.hidden = on;
      changed();
    },
    talk: ({ down }) => {
      emit("mood", { mood: down ? "listening" : "idle" });
      // sample mode has no microphone: a made-up voice level, 30 a second, so the lines can be seen
      clearInterval(mic);
      if (down) mic = window.setInterval(() => emit("level", Math.max(0, 0.45 + 0.4 * Math.sin(Date.now() / 130) * Math.sin(Date.now() / 370))), 33);
    },
    hush: () => {},
    connect: async ({ id, fields }) => {
      const keep = (saved[id] ??= {});
      for (const f of connectors.find((c) => c.id === id)?.fields ?? []) {
        const v = fields[f.key]?.trim();
        if (f.secret || v === undefined) continue;
        if (v) keep[f.key] = v;
        else delete keep[f.key];
      }
      s.connections[id] = { status: "testing", message: "Testing" };
      changed();
      await wait(700);
      if (Object.values(fields).some((v) => v.trim().toLowerCase() === "bad")) {
        s.connections[id] = { status: "reconnect", message: "The key was refused. Check it and try again." };
        changed();
        return { ok: false, message: "The key was refused. Check it and try again." };
      }
      s.connections[id] = { status: "ready", message: "Connection works", tested: new Date().toISOString() };
      changed();
      return { ok: true, message: "Connection works." };
    },
    fields: ({ id }) => ({ ...saved[id] }),
    disconnect: ({ id }) => {
      delete saved[id];
      delete s.connections[id];
      for (const r of Object.keys(s.roles) as Role[]) if (s.roles[r] === id) s.roles[r] = null;
      changed();
    },
    test: async ({ id }) => {
      await wait(500);
      const c = s.connections[id];
      if (!c) return { ok: false, message: "Not connected yet." };
      c.tested = new Date().toISOString();
      changed();
      return { ok: true, message: "Connection works." };
    },
    // Like the app: an agent offers its own default, and Claude Code also haiku, sonnet and opus.
    // A model connection lists what its server lists, by the names the server uses.
    models: ({ provider }) =>
      /^(claude-code|codex|gemini-cli|opencode|kimi-code)$/.test(provider)
        ? [{ id: provider, name: "Its own default" }, ...(provider === "claude-code" ? ["haiku", "sonnet", "opus"] : []).map((n) => ({ id: `${provider}:${n}`, name: n }))]
        : provider === "windows-voices"
          ? [{ id: provider, name: "Windows default" }, { id: `${provider}:Microsoft Zira`, name: "Microsoft Zira" }]
          : provider === "ollama"
            ? [["qwen3:32b", 20e9], ["qwen3:8b", 5.2e9], ["nomic-embed-text", 0.27e9]].map(([n, size]) => ({ id: `ollama:${n}`, name: n as string, size: size as number }))
            : (provider === "openai" ? ["gpt-4.1", "gpt-4.1-mini"] : [`${provider}-large`, `${provider}-small`]).map((n) => ({ id: `${provider}:${n}`, name: n })),
    download: ({ id }) => {
      if (timers.has(id)) return;
      const total = 100;
      // Ollama reports no size until the pull starts, and the model is ready once Ollama lists it.
      const ollama = !!ollamaOf(id);
      s.downloads[id] = { done: 0, total: ollama ? 0 : total, status: "downloading" };
      changed();
      // Tests take the same steps four times faster: a busy PC stretches each tick, and fewer of them fit its wait.
      const t = setInterval(() => {
        const d = s.downloads[id];
        if (!d) return clearInterval(t);
        d.total = total;
        d.done = Math.min(total, d.done + 4 + Math.random() * 6);
        if (d.done >= total) {
          if (d.status === "downloading" && !ollama) d.status = "installing";
          else {
            d.status = "ready";
            clearInterval(t);
            timers.delete(id);
          }
        }
        emit("download", { id, done: d.done, total, status: d.status });
        if (d.status !== "downloading") changed();
      }, import.meta.env.MODE === "test" ? 40 : 160);
      timers.set(id, t);
    },
    cancel_download: ({ id }) => {
      clearInterval(timers.get(id));
      timers.delete(id);
      delete s.downloads[id];
      changed();
    },
    delete_model: ({ id }) => {
      delete s.downloads[id];
      for (const r of Object.keys(s.roles) as Role[]) if (s.roles[r] === roleValue(id)) s.roles[r] = null;
      changed();
    },
    choose: ({ role, id }) => {
      if (connectors.some((c) => c.id === id && c.kind === "model")) throw new Error("Choose a model for this connection first.");
      s.roles[role] = roleValue(id);
      changed();
    },
    history: ({ query }) => history.filter((h) => h.text.toLowerCase().includes(query.toLowerCase())),
    first_order: () => "Open Calculator",
    forget_history: () => {
      history.length = 0;
      emit("forgotten", null);
    },
    undo_offered: () => {
      emit("undo", null);
      emit("reply", { id: `t${Date.now()}`, text: "Taken back.", done: true });
    },
    receipt: ({ task }) => {
      const h = history.find((x) => x.id === task);
      if (!h) throw new Error("No receipt for that task.");
      return {
        task,
        title: h.text,
        outcome: h.outcome,
        usd: h.usd,
        ms: h.ms,
        steps: [
          { text: "Read the request", outcome: "Explained", ms: 120 },
          { text: "Found 3 matching notes in Projects/Design", outcome: "Verified", ms: 900 },
          { text: "Inserted links under Today", outcome: "Applied", ms: 2300 },
          { text: "Reread the note to check the save", outcome: h.outcome, ms: 600 },
        ],
        trace: [["heard", 0], ["planned", 820], ["first step", 900], ["last step", 3800], ["first sound", 4100]],
        checks: [
          { effect: "Write \"Design links\" in Today", seen: "the result was seen", status: "checked" },
          { effect: "Save it", seen: h.outcome === "Verified" ? "the saved note was read back" : "sent, the result was not seen", status: h.outcome === "Verified" ? "checked" : "not_checked" },
        ],
      };
    },
    routines: () => clone(routines),
    run_routine: ({ name }) => {
      emit("toast", { text: `Started ${name}.`, kind: "info" });
    },
    continue_routine: ({ name }) => {
      routines = routines.map((r) => (r.name === name ? { ...r, stopped: null } : r));
    },
    rows_look: ({ text = "City\tNote\nDhaka\tMeeting at 4\nKhulna\tCall back", head = true, map }) => {
      const [first, ...rest] = text.trim().split(/\r?\n/).map((l) => l.split(/[\t,]/));
      return { text, head, columns: first.map((c, i) => ({ name: head ? c : "", sample: (head ? rest[0] : first)?.[i] ?? "" })), fields: ["Note"], map: map ?? [head && first.includes("Note") ? first.indexOf("Note") : null], rows: rest.length + (head ? 0 : 1), done: 0, last: null, presses: ["Send"] };
    },
    rows_start: ({ name }) => {
      emit("toast", { text: `Started ${name}.`, kind: "info" });
    },
    rows_asked: () => null,
    row_choose: ({ name }) => {
      routines = routines.map((r) => (r.name === name ? { ...r, stopped: null, rows: null } : r));
    },
    rows_go_on: ({ name }) => {
      routines = routines.map((r) => (r.name === name ? { ...r, rows: null } : r));
    },
    rows_again: () => {},
    row_leave: ({ name }) => {
      routines = routines.map((r) => (r.name === name ? { ...r, rows: null } : r));
    },
    rows_end: ({ name }) => {
      routines = routines.map((r) => (r.name === name ? { ...r, stopped: null, rows: null } : r));
    },
    try_routine: ({ name }) => `All ${routines.find((r) => r.name === name)?.steps ?? 0} steps found. Nothing was done.`,
    routine_open: ({ name }) => clone(opened[name] ?? { name, steps: [], fields: [] }),
    // Like App: a field a kept step uses must stay; fields no kept step uses are dropped.
    routine_edit: ({ name, order, fields }) => {
      const o = opened[name];
      const steps = order.map((i) => o.steps[i]);
      const kept = o.fields.map((f, i) => (steps.some((s) => s.includes(`[${f.name}]`)) ? i : -1)).filter((i) => i >= 0);
      const lost = kept.find((i) => !fields[i]);
      if (lost !== undefined) throw new Error(`A step uses the field ${o.fields[lost].name}. Remove that step first.`);
      const rename = (s: string) => kept.reduce((t, i) => t.split(`[${o.fields[i].name}]`).join(`[${fields[i]!.name}]`), s);
      opened[name] = { name, steps: steps.map(rename), fields: kept.map((i) => fields[i]!) };
      routines = routines.map((r) => (r.name === name ? { ...r, steps: steps.length, stopped: null } : r));
    },
    // Like Windows file names, routine names ignore case; a name in use is replaced only when asked.
    save_routine: ({ name, replace }) => {
      const same = (r: Routine) => r.name.toLowerCase() === name.toLowerCase();
      if (!replace && routines.some(same)) throw new Error(`There is already a routine called ${name}.`);
      routines = [...routines.filter((r) => !same(r)), { name, steps: 3, last_run: new Date().toISOString() }];
    },
    record: ({ on }) => (shown = (recording = on) ? null : { steps: ["Turn on Wrap lines", 'Write "Meeting at 4" in Body', "Press Save note"], fields: ["Meeting at 4"], left_out: ["Not recorded: a password box: passwords are never recorded"] }),
    record_state: () => recording,
    record_end: async () => {
      if (recording) await invoke("record", { on: false });
    },
    record_shown: () => shown,
    record_drop: () => {
      recording = false;
      shown = null;
    },
    save_recording: ({ name, replace }) => {
      const same = (r: Routine) => r.name.toLowerCase() === name.toLowerCase();
      if (!replace && routines.some(same)) throw new Error(`There is already a routine called ${name}.`);
      routines = [...routines.filter((r) => !same(r)), { name, steps: 3 }];
      shown = null;
    },
    delete_routine: ({ name }) => {
      routines = routines.filter((r) => r.name.toLowerCase() !== name.toLowerCase());
    },
    memory_list: ({ query }) => notes.filter((n) => (n.text + n.source).toLowerCase().includes(query.toLowerCase())),
    memory_save: ({ note }) => {
      notes = [{ id: `n${Date.now()}`, text: note, source: "Added by you", date: new Date().toISOString() }, ...notes];
    },
    memory_delete: ({ id }) => {
      notes = notes.filter((n) => n.id !== id);
    },
    mics: () => [
      { id: "default", name: "Default microphone" },
      { id: "headset", name: "Headset microphone" },
    ],
    hardware: () => ({ ram_mb: 16384, gpu: "", vram_mb: 0, cpu: "", threads: 8 }),
    // Sample open windows: the list matches by program file, like the app's stub.
    never_touch: () => {
      const open = [{ program: "chrome.exe", name: "Google Chrome" }, { program: "notepad.exe", name: "Notepad" }];
      const covers = Object.fromEntries(s.settings.control.blocked.map((b) => [b, open.filter((o) => o.program.toLowerCase() === b.toLowerCase()).map((o) => o.name)]));
      return { covers, open };
    },
    find_models: () => 0,
    scan_models: ({ folder }) => [
      { kind: "brain", name: "Qwen3.5-4B-Q4_K_M", path: `${folder}\\Qwen3.5-4B-Q4_K_M.gguf`, size: 3_413_361_504, context: 262144, tools: true, mmproj: `${folder}\\mmproj-F16.gguf`, params: 4.2, source: "GGUF file", voice: null, why: null },
      { kind: "brain", name: "tinyllama-chat", path: `${folder}\\tinyllama-chat.gguf`, size: 668_788_096, context: 2048, tools: false, mmproj: null, params: 1.1, source: "GGUF file", voice: null, why: "It cannot use tools, so it cannot act for you. It can only chat." },
      { kind: "speak", name: "en_US-lessac-medium", path: `${folder}\\en_US-lessac-medium.onnx`, size: 63_201_294, context: null, tools: false, mmproj: null, params: null, source: "Piper", voice: "piper-lessac-medium", why: null },
    ],
    ai_found: () => {
      // Here is what this sample has a connection for, as the app notes what it finds.
      const of = (id: string, name: string, kind: FoundAI["kind"], state: AIState, names: string[], installed = s.connections[id] !== undefined): FoundAI => ({ id, name, kind, installed, state: installed ? (s.connections[id]?.status === "ready" && s.roles.brain?.split(":")[0] === id ? "running" : state) : "missing", models: installed ? names.map((n) => ({ id: n ? `${id}:${n}` : id, name: n || "Its own default" })) : [], model: s.roles.brain?.split(":")[0] === id ? s.roles.brain : null });
      return [
        { ...of("claude-code", "Claude Code", "account", "ready", ["", "haiku", "sonnet", "opus"]), quick: "claude-code:haiku" },
        of("codex", "Codex", "account", "sign_in", [""]),
        of("ollama", "Ollama", "local", "stopped", ["qwen3:8b", "qwen3:32b"]),
        of("llama-cpp", "llama.cpp", "local", "stopped", ["qwen3.5-9b", "qwen3.5-4b"]),
      ];
    },
    // The sample llama.cpp cannot start, so the failed end can be seen too.
    ai_setup: async ({ id, model, role }) => {
      const name = connectors.find((c) => c.id === id)?.name ?? id, local = connectors.find((c) => c.id === id)?.local;
      const step = async (step: SetupStep["step"], say: string) => (emit("ai-setup", { id, step, say }), await wait(import.meta.env.MODE === "test" ? 30 : 900));
      await step("find", `Found ${name}.`);
      if (local) await step("start", `Starting ${name}.`);
      if (id === "llama-cpp") return { ok: false, state: "stopped", say: "Setup could not be completed. That model file is not there any more.", can: "" };
      await step("test", "Asking it a first question.");
      s.connections[id] = { status: "ready", message: "Connection works", tested: new Date().toISOString() };
      s.roles[role] = model ?? (id === "claude-code" ? "claude-code:haiku" : id);
      changed();
      await step("done", `${name} is ready.`);
      return { ok: true, state: "running", say: `${name} is ready.`, can: "" };
    },
    install_agent: ({ id }) => {
      s.connections[id] = { status: "installed", message: "Found on this PC. Not tried yet." };
      changed();
      return "Installed. Sign in with its own window if it asks.";
    },
    use_found: ({ found }) => {
      if (found.why) throw new Error(found.why);
      if (found.kind !== "brain") return `Found ${found.voice}. It is ready to use.`;
      s.roles.brain = `this-pc:${found.name}`;
      changed();
      return `${found.name} thinks for you now. Starting it on this PC.`;
    },
    import_models: () => "Nothing in that folder matched a voice model I know.",
    models_folder: () => modelsFolder,
    set_models_folder: ({ path }) => {
      if (!/^[a-zA-Z]:\\/.test(path.trim())) throw new Error("That folder does not exist. Give a full path, for example D:\\Models.");
      modelsFolder = path.trim();
      return `Models now go to ${modelsFolder}. No new models were found there.`;
    },
    open_models_folder: () => {},
    pick_folder: () => "D:\\Picked",
    open_docs: () => undefined,
    more_marks_now: () => ({}),
    marks_over: () => undefined,
    overlay_ready: () => undefined,
    page_ready: () => undefined,
    overlay_hot: () => undefined,
    backdrop: () => null, // a browser cannot read the desktop: Auto colour stays light
    open_main: () => undefined,
    check_pc: () => [
      { ok: true, line: "Hands, the part that acts: sees 9 windows and took a 320x180 picture" },
      { ok: false, line: "AI: No AI is chosen yet.", button: "Choose an AI", action: "connections/model" },
    ],
    problem_report: () => "C:\\Users\\You\\AppData\\Local\\SpaceCommand\\problem-report.txt",
    check_updates: () => `This is version ${version}, the newest.`,
    update_ready: () => null,
    update_now: () => undefined,
    open_bar: () => {
      emit("toast", s.paused ? { text: "Paused. Resume to type a request.", kind: "warn" } : { text: "The typing bar opens in the app.", kind: "info" });
    },
    say: async ({ text }) => {
      await stream(`say${Date.now()}`, text);
    },
    copy: ({ text }) => navigator.clipboard?.writeText(text),
    font_import: ({ name, data }) => {
      const m = /^([^\\/:*?"<>|]+)\.(ttf|otf|woff2?)$/i.exec(name);
      if (!m) throw new Error("Choose a .ttf, .otf, .woff or .woff2 font file.");
      fonts.set(m[1], data);
      return m[1];
    },
    fonts: () => [...fonts].map(([name, data]) => ({ name, data })),
    quit: () => {
      emit("toast", { text: "Quit closes the app. This browser preview stays open.", kind: "info" });
    },
    usage: () => ({
      usual_ms: 2400,
      today_usd: 0.035,
      month_usd: 0.84,
      days: Array.from({ length: 14 }, (_, i) => ({ date: day(13 - i), usd: Math.round((0.02 + Math.abs(Math.sin(i * 1.7)) * 0.11) * 1000) / 1000, tasks: 3 + ((i * 7) % 11) })),
      speed: [
        { stage: "Hear", p50_ms: 180, p95_ms: 320 },
        { stage: "Understand", p50_ms: 420, p95_ms: 900 },
        { stage: "Read screen", p50_ms: 60, p95_ms: 140 },
        { stage: "Act", p50_ms: 35, p95_ms: 90 },
        { stage: "Speak", p50_ms: 210, p95_ms: 380 },
      ],
      sent: [
        { when: new Date().toISOString(), line: "Sent to the seeing AI (gpt-4o): text and a picture, 84 KB" },
        { when: new Date().toISOString(), line: "Sent to Claude: text only, 3 KB" },
      ],
    }),
  };

  return {
    async run(cmd: string, args: unknown) {
      await wait(0);
      const h = (handlers as Record<string, (a: unknown) => unknown>)[cmd];
      if (!h) throw new Error(`Unknown command: ${cmd}`);
      return clone(await h(args));
    },
    on(ev: string, cb: (p: never) => void) {
      const set = subs.get(ev) ?? new Set();
      set.add(cb as (p: unknown) => void);
      subs.set(ev, set);
      return () => set.delete(cb as (p: unknown) => void);
    },
    emit,
  };
}

export const fake = import.meta.env.PROD ? (null as never) : makeFake(); // not in the shipped app: it always runs in Tauri
// Dev only: lets scripts/motion.mjs play task events (failed, stopped) into the browser preview.
if (import.meta.env.DEV) (globalThis as { __fake?: typeof fake }).__fake = fake;

/* ------------------------------------------------------------------ */
/* Fonts the person added                                             */
/* ------------------------------------------------------------------ */

const shown = new Set<string>();
async function addFont(name: string, data: BufferSource) {
  const face = new FontFace(name, data);
  await face.load();
  document.fonts.add(face);
  shown.add(name);
}

/** Registers in this window every saved font it does not have yet. */
export async function registerFonts() {
  for (const f of await invoke("fonts").catch(() => [])) {
    if (!shown.has(f.name)) await addFont(f.name, new Uint8Array(f.data)).catch(() => {}); // a damaged file: skip it
  }
}

let saved: Promise<void> | undefined;
/** Names of the added fonts this window can use; the saved ones are registered once per window. */
export const savedFonts = async () => (await (saved ??= registerFonts()), [...shown]);

/** Checks a font file, uses it here at once and saves it for every window. Resolves to its family name. */
export async function importFont(file: File): Promise<string> {
  const buf = await file.arrayBuffer();
  const data = Array.from(new Uint8Array(buf));
  await addFont(file.name.replace(/\.(ttf|otf|woff2?)$/i, ""), buf);
  return invoke("font_import", { name: file.name, data });
}

// Every window registers the saved fonts at start (jsdom has no FontFace).
if (typeof FontFace !== "undefined") void savedFonts();
