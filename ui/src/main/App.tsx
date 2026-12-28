import { useCallback, useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore } from "react";
import { AnimatePresence, motion } from "motion/react";
import type { IconName } from "../shared/icons";
import { Button, MenuItem, MenuLine, Popover, Tip, Toasts, sheets, useToast } from "../shared/ui";
import { invoke, inTauri, listen, type AppState } from "../shared/api";
import { connectors } from "./catalog";
import { themeOf, useApp, useMotionLevel } from "../shared/store";
import { MOODS, type Mood } from "../overlay/acting";
import { stage } from "./horizon/stage";
import { Arc } from "./horizon/Arc";
import { Bulb, type Lamp } from "./horizon/Bulb";
import { hardware } from "./pages/connections/OnThisPC";
import { isLight } from "./pages/first-run/Voice";
import { LiveProvider, useLive } from "./live";
import Home from "./pages/Home";
import Connections from "./pages/Connections";
import Work from "./pages/Work";
import Memory from "./pages/Memory";
import Activity from "./pages/Activity";
import Settings, { type Section } from "./pages/Settings";
import FirstRun from "./pages/FirstRun";
import "./app.css";
import { lang, onLang, said, t as tr } from "../lang";

const PC = "sc.pc"; // this PC's memory and graphics card, as the last start heard them
const lastPc = (): { ram_mb: number; gpu: string } | null => { try { return JSON.parse(localStorage.getItem(PC) ?? "null"); } catch { return null; } };

export type Page = "home" | "connections" | "work" | "memory" | "activity";
/** Connections tab a deep link opens, as in index.html#connections/model */
export type Tab = "app" | "model" | "voice" | "agent";
const TABS: Tab[] = ["app", "model", "voice", "agent"];
const NAV: { id: Page; label: string; icon: IconName }[] = [
  { id: "home", label: "Home", icon: "home" },
  { id: "connections", label: "Connections", icon: "connections" },
  { id: "work", label: "Work", icon: "work" },
  { id: "memory", label: "Memory", icon: "memory" },
  { id: "activity", label: "History", icon: "activity" },
];

// Deep links from the app: index.html#connections, #connections/voice, #work/rows, #settings/voice, #say (What can I say?)
function fromHash(): { page: Page; settings: Section | null; tab: Tab | null } {
  const [a, b] = location.hash.slice(1).split("/");
  if (a === "settings") return { page: "home", settings: (b as Section) || "general", tab: null };
  if (a === "say") return { page: "home", settings: null, tab: null };
  return { page: NAV.some((n) => n.id === a) ? (a as Page) : "home", settings: null, tab: a === "connections" && TABS.includes(b as Tab) ? (b as Tab) : null };
}

export default function App() {
  useSyncExternalStore(onLang, lang); // another language: everything below draws again, in place
  return (
    <Toasts>
      <LiveProvider>
        <Shell />
      </LiveProvider>
    </Toasts>
  );
}

/** The window's own size in the page's pixels; the text size zooms the page, so innerWidth would be wrong. */
function useSize(el: React.RefObject<HTMLElement | null>): [number, number] {
  const [size, set] = useState<[number, number]>([0, 0]);
  useLayoutEffect(() => {
    const read = () => set([el.current!.clientWidth, el.current!.clientHeight]);
    const seen = new ResizeObserver(read);
    seen.observe(el.current!);
    read();
    return () => seen.disconnect();
  }, [el]);
  return size;
}

function Shell() {
  const { app } = useApp();
  const live = useLive();
  const [page, setPage] = useState<Page>(() => fromHash().page);
  const [settings, setSettings] = useState<Section | null>(() => fromHash().settings);
  const [tab, setTab] = useState<Tab | null>(() => fromHash().tab);
  const [say, setSay] = useState(() => location.hash === "#say");

  useEffect(() => {
    const f = () => {
      const h = fromHash();
      setPage(h.page);
      setSettings(h.settings);
      setTab(h.tab);
      if (location.hash === "#say") setSay(true);
    };
    addEventListener("hashchange", f);
    return () => removeEventListener("hashchange", f);
  }, []);

  const go = useCallback((p: Page, t?: Tab) => {
    setPage(p);
    setTab(t ?? null);
    history.replaceState(null, "", "#" + p + (t ? "/" + t : ""));
  }, []);

  /* The sky and the ship */
  const win = useRef<HTMLDivElement>(null), sky = useRef<HTMLCanvasElement>(null), ship = useRef<HTMLCanvasElement>(null);
  const size = useSize(win), [W, H] = size;
  const level = useMotionLevel(), theme = themeOf(app.settings);
  // Which PC this is: what the last start heard, until the app answers. Not known, and the setting is "auto": the ship and the still picture come first.
  const [pc, setPc] = useState(lastPc), [late, setLate] = useState(false);
  const light = app.settings.general.light, still = light === "auto" && !pc ? null : isLight(light, pc?.ram_mb ?? 0), show = still ?? (late || null);
  useEffect(() => {
    const t = setTimeout(() => setLate(true), 300);
    hardware().then(({ ram_mb, gpu }) => {
      setPc({ ram_mb, gpu });
      stage.known(gpu);
      try { localStorage.setItem(PC, JSON.stringify({ ram_mb, gpu })); } catch { /* storage blocked: asked again next time */ }
    }, () => setPc((was) => was ?? { ram_mb: 0, gpu: "" }));
    return () => clearTimeout(t);
  }, []);
  // Escape leads Home too, when nothing was open. The first listener looks before a sheet or menu closes itself on the same key.
  const home = page === "home" || app.first_run;
  useEffect(() => {
    if (home) return;
    let free = false;
    const look = () => (free = !sheets.list.length && !document.querySelector(".pop"));
    const leave = (e: KeyboardEvent) => e.key === "Escape" && free && !e.defaultPrevented && !e.isComposing && go("home");
    addEventListener("keydown", look, true);
    addEventListener("keydown", leave);
    return () => (removeEventListener("keydown", look, true), removeEventListener("keydown", leave));
  }, [home, go]);
  const top = useSyncExternalStore(sheets.on, () => sheets.list.at(-1)), [, moved] = useState(0);
  useEffect(() => sheets.on(() => moved((n) => n + 1)), []);
  useLayoutEffect(() => stage.setCalm(level !== "full", level === "off"), [level]); // before mount: a calm start has no dawn
  useLayoutEffect(() => {
    if (show === null) return;
    const root = document.documentElement;
    const off = stage.mount(sky.current!, ship.current!, theme, show, pc?.gpu ?? null, (on) => sky.current?.classList.toggle("on", on));
    if ("dawn" in root.dataset) stage.start(() => (delete root.dataset.dawn, (root.dataset.dawned = "")));
    return off;
  }, [show]);
  useLayoutEffect(() => void document.documentElement.toggleAttribute("data-still", !!still), [still]);
  useEffect(() => { if (!app.first_run) stage.setTheme(theme); }, [theme, app.first_run]); // setup brings its own light
  useEffect(() => {
    const m = live.mood, known = (MOODS as readonly string[]).includes(m) && m !== "hidden" && m !== "leaving";
    stage.mood(app.paused ? "paused" : known ? (m as Mood) : "idle");
    if (m !== "listening" && m !== "speaking") stage.loud(0);
  }, [live.mood, app.paused]);
  useEffect(() => stage.setBusy(live.tasks[0]?.status === "running" || ["listening", "speaking", "thinking"].includes(live.mood)), [live.tasks, live.mood]);
  useEffect(() => {
    const offs = [listen("level", (v) => stage.loud(v)), listen("speak_level", (v) => stage.loud(v))];
    return () => offs.forEach((f) => f());
  }, []);
  useEffect(() => {
    const i = NAV.findIndex((n) => n.id === page), rtl = document.documentElement.dir === "rtl";
    if (!app.first_run) stage.view(i * 0.34 * (rtl ? -1 : 1), top ? 0.2 : page === "home" ? -0.02 : 0.07, page === "home" ? 1.9 : 2.5);
    if (top) {
      // on the upper edge of what is open, or half behind it where there is no room above
      const s = Math.max(56, Math.min(104, top.offsetTop * 1.1)), low = top.offsetTop < 48 + s * 0.5; // it would cover the window buttons: then it sits in the middle
      const x = top.offsetLeft + (low ? top.offsetWidth / 2 : rtl ? s * 0.9 : top.offsetWidth - s * 0.9);
      stage.place(x, Math.max(s * 0.42, top.offsetTop - s * 0.24), s, 40);
    } else if (page !== "home" && !app.first_run) {
      const s = H && H < 600 ? 72 : 104, edge = Math.max(W <= 900 ? 20 : 40, (W - 1240) / 2);
      const x = 14 + s < edge - s * 0.55 ? 14 + s : Math.max(14 + s, edge + 56 + s * 0.55); // beside the page, or beside its cross
      stage.place(rtl ? x : W - x, 54 + s * 0.78, s, 40);
    }
  });

  const word = titleStatus(app, live.tasks.some((t) => t.status === "waiting"));
  return (
    <div className="win" ref={win}>
      <canvas className="sky" ref={sky} aria-hidden="true" />
      <div className="floor" />
      <div className="drag" data-tauri-drag-region />
      <div className={`app ${app.first_run ? "dim" : ""}`} inert={app.first_run ? true : undefined}>
        <TopBar word={word} repair={() => go("connections", "model")} openSettings={setSettings} settings={!!settings} stop={page !== "home" || !!top} />
        <main className="content" tabIndex={-1} aria-label={tr(NAV.find((n) => n.id === page)?.label ?? "")}>
          <AnimatePresence mode="wait">
            {page === "home" && <Home key="home" go={go} say={say} setSay={setSay} size={size} away={!!top} />}
            {page === "connections" && <Connections key={`connections${tab ?? ""}`} tab={tab ?? "app"} />}
            {page === "work" && <Work key="work" />}
            {page === "memory" && <Memory key="memory" />}
            {page === "activity" && <Activity key="activity" openSettings={setSettings} />}
          </AnimatePresence>
        </main>
        <Arc places={NAV} page={page} go={go} W={W} />
      </div>
      <canvas className="ship" ref={ship} aria-hidden="true" />
      <WindowButtons />
      <AnimatePresence>{app.first_run && <FirstRun key="fr" />}</AnimatePresence>
      <Settings section={settings} onSection={(s) => (setSettings(s), s || go("home"))} />
    </div>
  );
}

/** Outside the page, so the window can be moved and closed during setup too. */
function WindowButtons() {
  const win = async (a: "minimize" | "toggleMaximize" | "close") => {
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    getCurrentWindow()[a]();
  };
  return (
    <div className="tb-win" title={inTauri ? undefined : tr("Window buttons work in the app, not in this browser preview.")}>
      <button disabled={!inTauri} aria-label={tr("Minimise")} onClick={() => win("minimize")}>
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
          <path d="M1 5h8" stroke="currentColor" strokeWidth="1.2" />
        </svg>
      </button>
      <button disabled={!inTauri} aria-label={tr("Maximise")} onClick={() => win("toggleMaximize")}>
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
          <rect x="1" y="1" width="8" height="8" rx="1.5" fill="none" stroke="currentColor" strokeWidth="1.2" />
        </svg>
      </button>
      <button disabled={!inTauri} aria-label={tr("Close to tray")} className="x" onClick={() => win("close")}>
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
          <path d="M1.5 1.5l7 7M8.5 1.5l-7 7" stroke="currentColor" strokeWidth="1.2" />
        </svg>
      </button>
    </div>
  );
}

/** `stop`: Home has its own Stop beside the box; on the other pages, and with something open over Home, it stands here. */
function TopBar({ word, repair, openSettings, settings, stop }: { word: string; repair: () => void; openSettings: (s: Section) => void; settings: boolean; stop: boolean }) {
  const { app } = useApp();
  const running = useLive().tasks.find((t) => t.status === "running");
  const toast = useToast();
  const [menu, setMenu] = useState(false);
  const more = useRef<HTMLButtonElement>(null);
  const close = useCallback(() => setMenu(false), []);
  const togglePause = () => invoke("pause", { on: !app.paused }).catch((e) => toast(e.message, "error"));
  return (
    <header className="top">
      <strong className="brand">Space Command</strong>
      <div className="tb-status">
        <AnimatePresence mode="popLayout" initial={false}>
          {running ? (
            <motion.div key="run" className="tb-run" initial={{ opacity: 0, y: -4 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, y: 4 }}>
              <Bulb lamp="work" />
              <span className="tb-run-t">{said(running.detail)}</span>
              {stop && (
                <Button size="sm" icon="stop" onClick={() => invoke("stop").catch((e) => toast(e.message, "error"))}>
                  {tr("Stop")}
                </Button>
              )}
            </motion.div>
          ) : (
            <motion.span key="idle" className="tb-idle" initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }}>
              {LAMP[word] === "bad" ? (
                <Button size="sm" kind="ghost" onClick={repair}>
                  <Bulb lamp="bad" />
                  <span className="tb-run-t">{tr(word)}</span>
                </Button>
              ) : (
                <>
                  <Bulb lamp={LAMP[word] ?? "off"} />
                  <span className="tb-run-t">{tr(word)}</span>
                </>
              )}
            </motion.span>
          )}
        </AnimatePresence>
      </div>
      <Tip text={app.paused ? tr("Resume") : tr("Pause")} below>
        <Button kind="ghost" icon={app.paused ? "play" : "pause"} onClick={togglePause} aria-pressed={app.paused} aria-label={app.paused ? tr("Resume") : tr("Pause")} />
      </Tip>
      <Tip text={tr("Settings")} below>
        <Button kind="ghost" icon="settings" onClick={() => openSettings("general")} aria-current={settings ? "page" : undefined} aria-label={tr("Settings")} />
      </Tip>
      <Tip text={tr("More")} below>
        <Button ref={more} kind="ghost" icon="more" onClick={() => setMenu((m) => !m)} aria-haspopup="menu" aria-expanded={menu} aria-label={tr("More")} />
      </Tip>
      <Popover anchor={more} open={menu} onClose={close} label={tr("More")} align="end" width={250}>
        <MenuItem icon={app.hidden ? "eye" : "eyeOff"} onSelect={() => (invoke("hide_character", { on: !app.hidden }).catch((e) => toast(e.message, "error")), close())}>
          {app.hidden ? tr("Unhide character") : tr("Hide character")}
        </MenuItem>
        <MenuItem icon="keyboard" onSelect={() => (openSettings("shortcuts"), close())} trail={tr("Keys")}>
          {tr("Shortcuts")}
        </MenuItem>
        <MenuItem icon="character" onSelect={() => (openSettings("character"), close())}>
          {tr("Character and captions")}
        </MenuItem>
        <MenuLine />
        <MenuItem icon="routines" onSelect={() => (invoke("set", { path: "first_run", value: true }), close())}>
          {tr("Run setup again")}
        </MenuItem>
        <MenuItem icon="about" onSelect={() => (openSettings("about"), close())} trail={`v${app.version}`}>
          {tr("About")}
        </MenuItem>
      </Popover>
    </header>
  );
}

// Screen-only apps (Obsidian, Spotify ...) have nothing to connect, so they never tick "Connect an app".
export function setupSteps(app: AppState) {
  const ready = (role: "brain" | "hear" | "speak") => app.roles[role] !== null;
  return [
    { label: tr("Choose an AI"), done: ready("brain"), page: "connections" as Page, tab: "model" as Tab },
    { label: tr("Add a voice"), done: ready("hear") || ready("speak"), page: "connections" as Page, tab: "voice" as Tab },
    { label: tr("Connect an app"), done: Object.keys(app.connections).some((k) => app.connections[k].status === "ready" && connectors.find((c) => c.id === k)?.kind === "app"), page: "connections" as Page, tab: "app" as Tab },
  ];
}

/** Paused, no AI yet or one not tried yet: dark. */
const LAMP: Record<string, Lamp> = { Ready: "on", "Waiting for your answer": "work", "Your AI needs attention": "bad", "Only this PC: choose a local AI": "bad" };

/** The title bar's word when nothing runs. A cloud AI cannot answer while Only this PC is on. */
export function titleStatus(app: AppState, waiting = false) { // shown through t()
  const brain = app.roles.brain;
  if (app.paused) return "Paused";
  if (waiting) return "Waiting for your answer";
  if (!brain) return "No AI chosen";
  const conn = brain.split(":")[0];
  if (app.settings.privacy.device_only && connectors.find((c) => c.id === conn)?.local === false) return "Only this PC: choose a local AI";
  // A found agent counts as Ready only after its first real answer.
  const st = app.connections[conn]?.status;
  return st === "installed" ? "Installed, not tried yet" : st === "offline" || st === "reconnect" ? "Your AI needs attention" : "Ready";
}
