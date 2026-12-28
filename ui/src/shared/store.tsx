import { createContext, useContext, useEffect, useMemo, useState, type ReactNode } from "react";
import { MotionConfig, useReducedMotion, type Transition } from "motion/react";
import { invoke, listen, inTauri, type AppState, type Settings } from "./api";
import { dateLocale, said, t as tr } from "../lang";

interface Ctx {
  app: AppState;
  set: (path: string, value: unknown) => Promise<void>;
}
const AppCtx = createContext<Ctx | null>(null);

export function useApp() {
  const c = useContext(AppCtx);
  if (!c) throw new Error("useApp outside AppProvider");
  return c;
}

// Text the person is still typing, kept in this window's storage: the app closes a window that has been
// hidden for a minute (review 6, #11) and makes it again when wanted, like the bar's draft.
export function useKept(key: string) {
  const [v, setV] = useState(() => {
    try {
      return localStorage.getItem(key) ?? "";
    } catch {
      return "";
    }
  });
  useEffect(() => {
    try {
      if (v) localStorage.setItem(key, v);
      else localStorage.removeItem(key);
    } catch {
      /* storage blocked */
    }
  }, [key, v]);
  return [v, setV] as const;
}

// One date style everywhere, in the Windows regional format the app reports.
export function useDates() {
  const loc = dateLocale(useApp().app.locale || undefined);
  const f = (iso: string, o: Intl.DateTimeFormatOptions) => new Date(iso).toLocaleString(loc, o);
  return {
    when: (iso: string) => f(iso, { dateStyle: "medium", timeStyle: "short" }),
    date: (iso: string) => f(iso, { dateStyle: "medium" }),
    time: (iso: string) => f(iso, { timeStyle: "short" }),
    day: (iso: string) => f(iso, { day: "numeric" }),
  };
}

// Read a dotted settings path: get(settings, "look.theme").
export function get(s: Settings, path: string): unknown {
  return path.split(".").reduce<unknown>((o, k) => (o as Record<string, unknown>)?.[k], s);
}

/** The theme that shows now: "system" is day or night, as in Windows. */
export const themeOf = (s: Settings, systemDark = matchMedia("(prefers-color-scheme: dark)").matches) => (s.look.theme === "system" ? (systemDark ? "dark" : "light") : s.look.theme) as "light" | "dark" | "purple";

/** The font and the accent of every new install stand for the look's own: its fonts, and the sun of the sky. */
export const OWN_FONT = "Geist", OWN_FONT_NAME = "Hanken Grotesk", OWN_ACCENT = "#5751DC";

function applyLook(s: Settings, systemDark: boolean) {
  const r = document.documentElement;
  const theme = themeOf(s, systemDark);
  r.dataset.theme = theme;
  try {
    localStorage.setItem("sc.theme", theme); // public/boot.js paints the next start in it
  } catch {
    /* storage blocked */
  }
  r.dataset.glass = s.look.glass ? "on" : "off";
  r.dataset.density = s.look.density;
  if (inTauri) r.dataset.tauri = "";
  r.style.setProperty("--glass", String(s.look.glass_strength));
  if (s.look.font === OWN_FONT) r.style.removeProperty("--font");
  else r.style.setProperty("--font", `"${s.look.font}", "Hanken Grotesk Variable", "Segoe UI Variable Text", system-ui, sans-serif`);
  r.style.zoom = String(s.look.scale);
  const pick = s.look.accent?.toLowerCase(), own = !pick || pick === OWN_ACCENT.toLowerCase() || !/^#[0-9a-f]{6}$/.test(pick);
  const sun = own ? {} : { "--sun": pick, "--sunball": mixHex(pick, "#ffffff", 0.25), "--accent": fitAccent(pick, theme).accent };
  for (const k of ["--sun", "--sunball", "--accent"] as const) r.style.setProperty(k, (sun as Record<string, string>)[k] ?? ""); // empty: the theme's own
}

const lum = (hex: string) => {
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255).map((v) => (v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
export const contrast = (a: string, b: string) => {
  const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p);
  return (x + 0.05) / (y + 0.05);
};
const mixHex = (a: string, b: string, t: number) => "#" + [1, 3, 5].map((i) => Math.round(parseInt(a.slice(i, i + 2), 16) * (1 - t) + parseInt(b.slice(i, i + 2), 16) * t).toString(16).padStart(2, "0")).join("");

// The accent is also used as text, so it must read at 4.5:1 on a pane with the least helpful cloud behind it: darker
// on light, lighter on dark and purple. Text on it is white or near-black, whichever reads better.
export function fitAccent(hex: string, theme: "light" | "dark" | "purple") {
  const bg = { light: "#c6d8ee", dark: "#202f4e", purple: "#6b4069" }[theme];
  const to = theme === "light" ? "#000000" : "#ffffff";
  let accent = hex.toLowerCase();
  for (let t = 0.05; contrast(accent, bg) < 4.5 && t <= 1; t += 0.05) accent = mixHex(hex.toLowerCase(), to, t);
  const ink = contrast(accent, "#ffffff") >= contrast(accent, "#0f0f1a") ? "#ffffff" : "#0f0f1a";
  return { accent, ink };
}

export function AppProvider({ children }: { children: ReactNode }) {
  const [app, setApp] = useState<AppState | null>(null);
  const [systemDark, setSystemDark] = useState(() => matchMedia("(prefers-color-scheme: dark)").matches);
  // r36c: a failed first read said nothing: the window stayed blank.
  const [failed, setFailed] = useState("");
  const load = () => invoke("state").then((a) => (setApp(a), setFailed("")), (e: Error) => setFailed(e.message));

  useEffect(() => {
    load();
    const off = listen("state", setApp);
    const mq = matchMedia("(prefers-color-scheme: dark)");
    const onMq = () => setSystemDark(mq.matches);
    mq.addEventListener("change", onMq);
    return () => {
      off();
      mq.removeEventListener("change", onMq);
    };
  }, []);

  useEffect(() => {
    if (app) applyLook(app.settings, systemDark);
  }, [app, systemDark]);

  const ctx = useMemo<Ctx | null>(
    () =>
      app && {
        app,
        // Optimistic: the switch moves at once; the app's `state` event confirms or corrects it.
        set: async (path, value) => {
          setApp((a) => {
            if (!a) return a;
            const next = structuredClone(a);
            if (path === "first_run") next.first_run = Boolean(value);
            else {
              const parts = path.split(".");
              let o = next.settings as unknown as Record<string, unknown>;
              for (const p of parts.slice(0, -1)) o = o[p] as Record<string, unknown>;
              o[parts[parts.length - 1]] = value;
            }
            return next;
          });
          try {
            await invoke("set", { path, value });
          } catch (e) {
            invoke("state").then(setApp);
            throw e;
          }
        },
      },
    [app],
  );

  if (!ctx)
    return failed ? (
      <main className="state-failed" role="alert">
        <p>{tr("Space Command could not load its settings.")}</p>
        <p>{said(failed)}</p>
        <button type="button" onClick={load}>
          {tr("Try again")}
        </button>
      </main>
    ) : null;
  return (
    <AppCtx.Provider value={ctx}>
      <Motion>{children}</Motion>
    </AppCtx.Provider>
  );
}

/* Motion: one place decides how lively things are. */

type Level = "full" | "gentle" | "off";
const LevelCtx = createContext<Level>("full");

function Motion({ children }: { children: ReactNode }) {
  const { app } = useApp();
  const os = useReducedMotion();
  const level: Level = os ? "off" : app.settings.motion;
  useEffect(() => void (document.documentElement.dataset.motion = level), [level]);
  return (
    <LevelCtx.Provider value={level}>
      <MotionConfig reducedMotion={level === "off" ? "always" : "never"}>{children}</MotionConfig>
    </LevelCtx.Provider>
  );
}

export const useMotionLevel = () => useContext(LevelCtx);

const springs = {
  // Press and toggles: fast, no visible overshoot.
  snap: { type: "spring", stiffness: 700, damping: 42, mass: 0.6 },
  // Sheets and popovers: soft expansion, about 1 to 3 percent overshoot.
  sheet: { type: "spring", stiffness: 420, damping: 34, mass: 0.9 },
  // Layout shifts, sliding pills.
  glide: { type: "spring", stiffness: 500, damping: 38 },
  // Dismissals are quicker than arrivals.
  out: { type: "tween", duration: 0.16, ease: [0.4, 0, 1, 1] },
  // Page and tab changes: quick swap out, short rise in (about 240 ms in all).
  page: { type: "tween", duration: 0.18, ease: [0.2, 0.8, 0.2, 1] },
  swap: { type: "tween", duration: 0.06, ease: "linear" },
} satisfies Record<string, Transition>;

export function useSpring(name: keyof typeof springs): Transition {
  const level = useMotionLevel();
  if (level === "off") return { duration: 0.12, ease: "linear" };
  if (level === "gentle") return name === "out" || name === "swap" ? springs[name] : { type: "tween", duration: 0.2, ease: [0.2, 0.8, 0.2, 1] };
  return springs[name];
}
