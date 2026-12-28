import { useState, type ReactNode, type Ref } from "react";
import { AnimatePresence, motion } from "motion/react";
import { Icon, hoverable, type IconName } from "../icons";
import { useSpring } from "../store";
import { cx } from "./cx";
import { t } from "../../lang";

/* List row ---------------------------------------------------------------- */

export function Row({ icon, title, detail, trail, onClick, active, as = "button", label }: { icon?: IconName | ReactNode; title: ReactNode; detail?: ReactNode; trail?: ReactNode; onClick?: () => void; active?: boolean; as?: "button" | "div"; label?: string }) {
  const Tag = as === "button" ? motion.button : motion.div;
  return (
    <Tag className={cx("row", active && "on", as === "button" && "row-b")} onClick={onClick} aria-label={label} {...hoverable} whileTap={as === "button" ? { scale: 0.99 } : undefined} aria-current={active || undefined}>
      {icon && <span className="row-ic">{typeof icon === "string" ? <Icon name={icon as IconName} /> : icon}</span>}
      <span className="row-main">
        <span className="row-t">{title}</span>
        {detail && <span className="row-d">{detail}</span>}
      </span>
      {trail && <span className="row-trail">{trail}</span>}
    </Tag>
  );
}

/** A sentence with one part in *stars* set in italics: the stars stay with the words in every language. */
export const Em = ({ s }: { s: string }) => s.split("*").map((x, i) => (i % 2 ? <em key={i}>{x}</em> : x));

/* More: settings nobody needs on day one stay folded away until asked for --- */

export function More({ children }: { children: ReactNode }) {
  const [open, setOpen] = useState(false);
  return (
    <div className="more">
      <button type="button" className="more-b" aria-expanded={open} onClick={() => setOpen((o) => !o)}>
        {t("More")}
        <span className={cx("chev", open && "up")}>
          <Icon name="chevronDown" size={14} />
        </span>
      </button>
      {open && <div className="more-body">{children}</div>}
    </div>
  );
}

/* Group: a rounded block of setting rows ---------------------------------- */

export function Group({ title, children, note, ref }: { title?: string; children: ReactNode; note?: ReactNode; ref?: Ref<HTMLElement> }) {
  return (
    <section className="group" ref={ref}>
      {title && <h3 className="group-t">{title}</h3>}
      <div className="group-b">{children}</div>
      {note && <p className="group-n">{note}</p>}
    </section>
  );
}

export function Setting({ label, help, children, stack }: { label: string; help?: ReactNode; children: ReactNode; stack?: boolean }) {
  return (
    <div className={cx("setting", stack && "stack")}>
      <div className="setting-l">
        <span className="setting-t">{label}</span>
        {help && <span className="setting-h">{help}</span>}
      </div>
      <div className="setting-c">{children}</div>
    </div>
  );
}

/* Empty state --------------------------------------------------------------- */

export function Empty({ icon, title, text, action }: { icon?: IconName; title: string; text?: string; action?: ReactNode }) {
  return (
    <motion.div className="empty" initial={{ opacity: 0, y: 6 }} animate={{ opacity: 1, y: 0 }}>
      {icon && (
        <motion.span className="empty-ic" {...hoverable}>
          <Icon name={icon} size={30} />
        </motion.span>
      )}
      <h3>{title}</h3>
      {text && <p>{text}</p>}
      {action}
    </motion.div>
  );
}

export function Loading({ text }: { text: string }) {
  return (
    <div className="loading" role="status">
      <span className="sr-only">{text}</span>
      <i />
      <i />
      <i />
    </div>
  );
}

/* Progress ------------------------------------------------------------------- */

export function Progress({ value, label }: { value: number | null; label: string }) {
  const glide = useSpring("glide");
  return (
    <div className="prog" role="progressbar" aria-label={label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={value === null ? undefined : Math.round(value * 100)}>
      {value === null ? <span className="prog-run" /> : <motion.span className="prog-fill" initial={false} animate={{ width: `${Math.max(2, value * 100)}%` }} transition={glide} />}
    </div>
  );
}

export function Pill({ tone = "plain", children }: { tone?: "plain" | "ok" | "warn" | "bad" | "accent"; children: ReactNode }) {
  return <span className={cx("pill", tone)}>{children}</span>;
}

/* Fade in a page or block once. */
export function Reveal({ children, delay = 0, className }: { children: ReactNode; delay?: number; className?: string }) {
  const sheet = useSpring("sheet");
  return (
    <motion.div className={className} initial={{ opacity: 0, y: 8 }} animate={{ opacity: 1, y: 0, transition: { ...sheet, delay } }}>
      {children}
    </motion.div>
  );
}

// Swaps a page or tab: the old one leaves quickly, the new one rises in (about 240 ms in all).
export function Swap({ k, children, className }: { k: string; children: ReactNode; className?: string }) {
  const page = useSpring("page"), swap = useSpring("swap");
  return (
    <AnimatePresence mode="wait" initial={false}>
      <motion.div key={k} className={className} initial={{ opacity: 0, y: 6 }} animate={{ opacity: 1, y: 0, transition: page }} exit={{ opacity: 0, transition: swap }}>
        {children}
      </motion.div>
    </AnimatePresence>
  );
}
