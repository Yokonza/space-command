import { useEffect, useState, type KeyboardEvent as RKeyboardEvent } from "react";
import { AnimatePresence, motion } from "motion/react";
import { listen } from "./api";
import "./ui.css";
import { cx } from "./parts/cx";
import { t } from "../lang";
export * from "./parts/buttons";
export * from "./parts/menus";
export * from "./parts/fields";
export * from "./parts/sheets";
export * from "./parts/toasts";
export * from "./parts/rows";

/* Key recorder ------------------------------------------------------------ */

const MODS = ["ctrl", "alt", "shift", "win"] as const;
export function keyName(e: KeyboardEvent | RKeyboardEvent): string | null {
  const k = e.key;
  // Ctrl+Win alone is a held talk key (Hands accepts it); other modifiers alone wait for a key
  if (["Control", "Alt", "Shift", "Meta", "OS"].includes(k)) return e.ctrlKey && e.metaKey && !e.altKey && !e.shiftKey ? "ctrl+win" : null;
  const mods = [e.ctrlKey && "ctrl", e.altKey && "alt", e.shiftKey && "shift", e.metaKey && "win"].filter(Boolean) as string[];
  const base = e.code === "Space" ? "space" : k.length === 1 ? k.toLowerCase() : k.toLowerCase().replace("arrow", "");
  return [...mods, base].join("+");
}

// One key alone, as Hands names it (hands/src/input.rs `vk`), with the name people know.
export const ONE_KEYS: Record<string, string> = { rightctrl: "Right Ctrl", rightalt: "Right Alt", capslock: "Caps Lock", pause: "Pause", scrolllock: "Scroll Lock", f8: "F8", f9: "F9", f10: "F10" };
const keyText = (k: string) => ONE_KEYS[k] ?? (k === "win" ? "Win" : k.length <= 1 ? k.toUpperCase() : k[0].toUpperCase() + k.slice(1));

export function Keys({ combo }: { combo: string }) {
  if (!combo) return <span className="keys">{t("Off")}</span>; // an empty talk key: talking is off
  return (
    <span className="keys">
      {combo.split("+").flatMap((k) => [" ", <kbd key={k}>{keyText(k)}</kbd>])}
    </span>
  );
}

// The named keys a shortcut may end on, as Hands names them (hands/src/input.rs `vk`). Besides these: a letter,
// digit or punctuation key, and F1 to F24. The test `the_recorder_offers_only_keys_hands_reads` compares the two.
export const SHORTCUT_KEYS = ["enter", "escape", "tab", "space", "backspace", "delete", "insert", "home", "end", "pageup", "pagedown", "up", "down", "left", "right"];
export const shortcutKey = (k: string) => SHORTCUT_KEYS.includes(k) || /^f([1-9]|1\d|2[0-4])$/.test(k) || (k.length === 1 && k !== "+" && k > " " && k <= "~");

export const pretty = (c: string) => c.split("+").map(keyText).join("+");
// Keys the app found already taken by another program on this PC (it says so in a toast).
const elsewhere = new Set<string>();
const elsewhereSubs = new Set<() => void>();
listen("toast", (t) => {
  const m = /^Another program already uses (\S+?)\./.exec(t.text);
  if (m) (elsewhere.add(m[1].toLowerCase()), elsewhereSubs.forEach((f) => f()));
});
const SPARE = ["ctrl+shift+space", "alt+shift+space", "ctrl+alt+k", "ctrl+shift+k", "alt+shift+k", "ctrl+alt+j"];
const spare = (taken: string[]) => SPARE.find((k) => !taken.includes(k) && !elsewhere.has(k));

export const talkHelp = (mode: string) =>
  mode === "toggle" ? t("Press to speak, press again to stop.") : mode === "hands_free" ? t("Tap to talk freely, tap again to stop. Two quick taps quit Space Command.") : t("Hold and speak.");

export function KeyRecorder({ value, onChange, label, taken = [] }: { value: string; onChange: (v: string) => void; label: string; taken?: string[] }) {
  const [rec, setRec] = useState(false);
  const [note, setNote] = useState<string | null>(null);
  const [, tick] = useState(0);
  useEffect(() => {
    const f = () => tick((n) => n + 1);
    elsewhereSubs.add(f);
    return () => void elsewhereSubs.delete(f);
  }, []);
  const free = spare([...taken, value]);
  const tryFree = free ? ` ${t("Try {keys}.", { keys: pretty(free) })}` : "";
  const clash = elsewhere.has(value) ? t("Another app on this PC already uses {keys}, so it will not work here.", { keys: pretty(value) }) + tryFree : null;
  const onKey = (e: RKeyboardEvent<HTMLButtonElement>) => {
    if (!rec) return;
    e.preventDefault();
    e.stopPropagation();
    if (e.key === "Escape" && !e.ctrlKey && !e.altKey) {
      setRec(false);
      setNote(null);
      return;
    }
    const combo = keyName(e);
    if (!combo) return;
    const key = combo.split("+").pop()!;
    if (combo !== "ctrl+win" && !shortcutKey(key)) return setNote(t("{keys} cannot be part of a shortcut. Pick another key.", { keys: pretty(key) }));
    if (!MODS.some((m) => combo.startsWith(m + "+"))) return setNote(t("Use at least one of Ctrl, Alt, Shift or Win."));
    if (taken.includes(combo)) return setNote(t("Another shortcut already uses these keys."));
    if (elsewhere.has(combo)) return setNote(t("Another app on this PC already uses {keys}.", { keys: pretty(combo) }) + tryFree);
    setRec(false);
    setNote(combo.includes("ctrl") && combo.includes("win") ? t("Wispr Flow also uses Ctrl+Win. If you have it, one of the two will miss the keys.") : null);
    onChange(combo);
  };
  return (
    <div className="keyrec">
      <motion.button className={cx("keyrec-b", rec && "rec")} aria-label={`${label}: ${rec ? t("Press keys") : value ? pretty(value).replaceAll("+", " ") : t("Off")}`} onClick={() => setRec((r) => !r)} onKeyDown={onKey} onBlur={() => setRec(false)} whileTap={{ scale: 0.97 }}>
        <AnimatePresence mode="wait" initial={false}>
          {rec ? (
            <motion.span key="r" className="keyrec-hint" initial={{ opacity: 0, y: 3 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, y: -3 }}>
              <span className="dot" /> {t("Press keys")}
            </motion.span>
          ) : (
            <motion.span key="v" initial={{ opacity: 0, y: 3 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, y: -3 }}>
              <Keys combo={value} />
            </motion.span>
          )}
        </AnimatePresence>
      </motion.button>
      <AnimatePresence>
        {(note || clash) && (
          <motion.p role="status" className="keyrec-note" initial={{ opacity: 0, height: 0 }} animate={{ opacity: 1, height: "auto" }} exit={{ opacity: 0, height: 0 }}>
            {note ?? clash}
            {free && (note ?? clash)!.endsWith(tryFree) && (
              <button className="keyrec-use" onClick={() => (setNote(null), setRec(false), onChange(free))}>
                {t("Use {name}", { name: pretty(free) })}
              </button>
            )}
          </motion.p>
        )}
      </AnimatePresence>
    </div>
  );
}
