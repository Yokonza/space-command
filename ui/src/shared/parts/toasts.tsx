import { createContext, useCallback, useContext, useEffect, useState, type ReactNode } from "react";
import { AnimatePresence, motion } from "motion/react";
import { Icon } from "../icons";
import { useApp, useSpring } from "../store";
import { invoke, listen } from "../api";
import { capital } from "../capital";
import { cx } from "./cx";
import { said, t as tr } from "../../lang";

/* Toasts ------------------------------------------------------------------ */

type ToastT = { id: number; text: string; kind: "info" | "ok" | "warn" | "error"; undo?: () => void; offer?: boolean };
const ToastCtx = createContext<(text: string, kind?: ToastT["kind"], undo?: () => void) => void>(() => {});
export const useToast = () => useContext(ToastCtx);

export const UNDO_MS = 6000;
/** How long the Undo of an order that was done stays. */
export const OFFER_MS = 10000;
/** Runs `act` after 6 s unless the returned undo is called first. */
export function later(act: () => unknown, ms = UNDO_MS) {
  const t = setTimeout(act, ms);
  return () => clearTimeout(t);
}
/** A delete with Undo instead of a dialog: `hide` it now, delete after 6 s, `restore` on Undo or failure. */
export function useLater() {
  const toast = useToast();
  return (text: string, act: () => Promise<unknown>, restore: () => void = () => {}) => {
    const undo = later(() => act().catch((e) => (restore(), toast((e as Error).message, "error"))));
    toast(text, "info", () => (undo(), restore()));
  };
}

export function Toasts({ children }: { children: ReactNode }) {
  const [list, setList] = useState<ToastT[]>([]);
  const sheet = useSpring("sheet");
  const drop = useCallback((id: number) => setList((l) => l.filter((t) => t.id !== id)), []);
  const push = useCallback(
    (text: string, kind: ToastT["kind"] = "info", undo?: () => void) => {
      const id = Date.now() + Math.random();
      setList((l) => [...l.slice(-2), { id, text, kind, undo }]);
      // Errors stay until closed. An Undo stays as long as it can still undo.
      if (kind !== "error") setTimeout(() => drop(id), undo ? UNDO_MS : 3800);
    },
    [drop],
  );
  useEffect(() => listen("toast", (t) => push(t.text, t.kind)), [push]);
  const setup = useApp().app.first_run; // its first step has an Undo of its own
  useEffect(
    () =>
      listen("undo", (u) => {
        const others = (l: ToastT[]) => l.filter((t) => !t.offer);
        if (!u || setup) return setList(others);
        const id = Date.now() + Math.random();
        const undo = () => void invoke("undo_offered", u).catch((e) => push((e as Error).message, "error"));
        setList((l) => [...others(l).slice(-2), { id, text: capital(u.what), kind: "info", undo, offer: true }]);
        setTimeout(() => drop(id), OFFER_MS);
      }),
    [push, drop, setup],
  );
  return (
    <ToastCtx.Provider value={push}>
      {children}
      <div className="toasts" aria-live="polite" aria-relevant="additions">
        <AnimatePresence>
          {list.map((t) => (
            <motion.div layout key={t.id} className={cx("toast", t.kind)} role={t.kind === "error" ? "alert" : "status"} initial={{ opacity: 0, y: 14, scale: 0.96 }} animate={{ opacity: 1, y: 0, scale: 1, transition: sheet }} exit={{ opacity: 0, scale: 0.96, transition: { duration: 0.16 } }}>
              <Icon name={t.kind === "ok" ? "check" : "about"} size={16} />
              <span>{said(t.text)}</span>
              {t.undo && (
                <button className="toast-undo" onClick={() => (t.undo!(), drop(t.id))}>
                  <Icon name="undo" size={13} /> {tr("Undo")}
                </button>
              )}
              <button className="toast-x" aria-label={tr("Dismiss")} onClick={() => drop(t.id)}>
                <Icon name="close" size={12} />
              </button>
            </motion.div>
          ))}
        </AnimatePresence>
      </div>
    </ToastCtx.Provider>
  );
}
