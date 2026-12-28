import { useEffect, useId, useLayoutEffect, useRef, useState, type KeyboardEvent as RKeyboardEvent, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { AnimatePresence, motion } from "motion/react";
import { useSpring } from "../store";
import { cx } from "./cx";
import { place } from "./place";
import { Button } from "./buttons";
import { t as tr } from "../../lang";

/** Open sheets, the last on top: the window's ship sits on that one's edge. */
export const sheets = {
  list: [] as HTMLElement[],
  subs: new Set<() => void>(),
  on: (f: () => void) => (sheets.subs.add(f), () => void sheets.subs.delete(f)),
};
const tell = () => sheets.subs.forEach((f) => f());

/* Sheet: centred modal, focus kept inside, Escape closes, focus restored ---- */

export function Sheet({ open, onClose, title, children, width = 560, className, labelHidden }: { open: boolean; onClose: () => void; title: string; children: ReactNode; width?: number | string; className?: string; labelHidden?: boolean }) {
  const ref = useRef<HTMLDivElement>(null);
  const back = useRef<HTMLElement | null>(null);
  const id = useId();
  const sheet = useSpring("sheet");
  const sheetT = useSpring("page");
  const out = useSpring("out");

  // Remember what had focus before any autofocused child takes it.
  const was = useRef(false);
  if (open && !was.current) back.current = document.activeElement as HTMLElement;
  was.current = open;

  useEffect(() => {
    if (!open) return;
    const t = setTimeout(() => {
      const el = ref.current?.querySelector<HTMLElement>("[autofocus], [data-autofocus]") ?? ref.current;
      el?.focus();
    }, 0);
    return () => {
      clearTimeout(t);
      back.current?.focus?.();
    };
  }, [open]);

  useLayoutEffect(() => {
    const el = ref.current;
    if (!open || !el) return;
    sheets.list = [...sheets.list, el];
    const size = new ResizeObserver(tell);
    size.observe(el);
    tell();
    return () => {
      size.disconnect();
      sheets.list = sheets.list.filter((x) => x !== el);
      tell();
    };
  }, [open]);

  // Focus can leave the sheet without the person moving it (the focused button was replaced): Escape still closes it.
  // With focus inside a dialog, that dialog's own handler decides.
  useEffect(() => {
    if (!open) return;
    const esc = (e: KeyboardEvent) => e.key === "Escape" && !(document.activeElement as HTMLElement | null)?.closest?.('[role="dialog"]') && onClose();
    document.addEventListener("keydown", esc);
    return () => document.removeEventListener("keydown", esc);
  }, [open, onClose]);

  const onKey = (e: RKeyboardEvent) => {
    if (e.key === "Escape") {
      e.stopPropagation();
      onClose();
    }
    if (e.key !== "Tab" || !ref.current) return;
    const f = [...ref.current.querySelectorAll<HTMLElement>('button:not([disabled]), input, select, textarea, [tabindex="0"], a[href]')].filter((x) => x.offsetParent !== null && x.tabIndex >= 0);
    if (!f.length) return;
    const [a, z] = [f[0], f[f.length - 1]];
    if (e.shiftKey && (document.activeElement === a || document.activeElement === ref.current)) {
      e.preventDefault();
      z.focus();
    } else if (!e.shiftKey && document.activeElement === z) {
      e.preventDefault();
      a.focus();
    }
  };

  /** A press beside the sheet closes it. On one of the five places, which stay in sight, it goes there too. */
  const beside = (e: { clientX: number; clientY: number }) => {
    const last = sheets.list.length === 1; // a sheet under this one stays open, over the same page
    const place = document.elementsFromPoint?.(e.clientX, e.clientY).map((x) => x.closest<HTMLElement>(".arc-c")).find(Boolean);
    onClose();
    if (last) place?.click();
  };

  return createPortal(
    <AnimatePresence>
      {open && (
        <motion.div className="scrim" key="scrim" initial={{ opacity: 0 }} animate={{ opacity: 1, transition: sheetT }} exit={{ opacity: 0, transition: out }} onPointerDown={(e) => e.target === e.currentTarget && beside(e)}>
          <motion.div
            ref={ref}
            role="dialog"
            aria-modal="true"
            aria-labelledby={id}
            tabIndex={-1}
            className={cx("sheet glass", className)}
            style={{ width }}
            onKeyDown={onKey}
            initial={{ opacity: 0, scale: 0.94, y: 60 }}
            animate={{ opacity: 1, scale: 1, y: 0, transition: sheet }}
            exit={{ opacity: 0, scale: 0.97, y: 30, transition: out }}
          >
            <header className="sheet-h">
              <h2 id={id} className={cx(labelHidden && "sr")}>
                {title}
              </h2>
              <Tip text={tr("Close")}>
                <Button kind="ghost" size="sm" icon="close" aria-label={tr("Close")} onClick={onClose} className="sheet-x" />
              </Tip>
            </header>
            {children}
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>,
    document.body,
  );
}

/* Tooltip ---------------------------------------------------------------- */

export function Tip({ text, children, below }: { text: string; children: ReactNode; /** Under it: there is no room above in the top bar. */ below?: boolean }) {
  const [show, setShow] = useState(false);
  const [at, setAt] = useState({ x: 0, y: 0 });
  const ref = useRef<HTMLSpanElement>(null);
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  const id = useId();
  const open = (delay: number) => {
    clearTimeout(timer.current);
    timer.current = setTimeout(() => {
      const r = ref.current && place(ref.current);
      if (r) setAt({ x: r.left + r.width / 2, y: below ? r.bottom : r.top });
      setShow(true);
    }, delay);
  };
  const close = () => {
    clearTimeout(timer.current);
    setShow(false);
  };
  useEffect(() => () => clearTimeout(timer.current), []);
  return (
    <span ref={ref} className="tip-wrap" aria-describedby={show ? id : undefined} onPointerEnter={() => open(450)} onPointerLeave={close} onFocus={(e) => e.target.matches(":focus-visible") && open(200)} onBlur={close} onPointerDown={close}>
      {children}
      {createPortal(
        <AnimatePresence>
          {show && (
            <motion.span id={id} role="tooltip" className={cx("tip", below && "below")} style={{ left: at.x, top: at.y }} initial={{ opacity: 0, y: below ? -2 : 2, x: "-50%" }} animate={{ opacity: 1, y: below ? 6 : -6, x: "-50%" }} exit={{ opacity: 0, y: below ? 3 : -3, x: "-50%", transition: { duration: 0.1 } }}>
              {text}
            </motion.span>
          )}
        </AnimatePresence>,
        document.body,
      )}
    </span>
  );
}

/* Ask: our own yes or no, in place of the browser's confirm box ---------- */

type Question = { title: string; line: string; yes: string; done: (ok: boolean) => void };

/** `const [asking, ask] = useAsk()`: render `asking`, and `await ask(title, line, yes)` is true on the yes button. */
export function useAsk() {
  const [q, setQ] = useState<Question | null>(null);
  const ask = (title: string, line: string, yes: string) => new Promise<boolean>((done) => setQ({ title, line, yes, done }));
  const end = (ok: boolean) => {
    q?.done(ok);
    setQ(null);
  };
  const asking = (
    <Sheet open={!!q} onClose={() => end(false)} title={q?.title ?? ""} width={440}>
      <div className="sheet-body">
        <p className="faint">{q?.line}</p>
        <div className="sheet-actions">
          <Button onClick={() => end(false)}>{tr("Not now")}</Button>
          <Button kind="primary" onClick={() => end(true)} data-autofocus>
            {q?.yes}
          </Button>
        </div>
      </div>
    </Sheet>
  );
  return [asking, ask] as const;
}
