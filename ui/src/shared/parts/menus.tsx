import { useCallback, useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent as RKeyboardEvent, type ReactNode, type RefObject } from "react";
import { createPortal } from "react-dom";
import { AnimatePresence, motion } from "motion/react";
import { Icon, hoverable, type IconName } from "../icons";
import { useSpring } from "../store";
import { cx } from "./cx";
import { place as placeOf } from "./place";
import { t } from "../../lang";

/* Popover: floating menu anchored to a trigger --------------------------- */

function useOutside(refs: RefObject<HTMLElement | null>[], on: boolean, close: () => void) {
  useEffect(() => {
    if (!on) return;
    const f = (e: PointerEvent) => {
      if (!refs.some((r) => r.current?.contains(e.target as Node))) close();
    };
    document.addEventListener("pointerdown", f, true);
    return () => document.removeEventListener("pointerdown", f, true);
  }, [on, close, refs]);
}

export function Popover({ anchor, open, onClose, children, label, role = "menu", align = "start", place = "below", width }: { anchor: RefObject<HTMLElement | null>; open: boolean; onClose: () => void; children: ReactNode; label: string; role?: "menu" | "listbox" | "dialog"; align?: "start" | "end"; place?: "below" | "above"; width?: number }) {
  const ref = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState<{ x: number; y: number; w: number; up: boolean; room: number }>({ x: 0, y: 0, w: 0, up: false, room: 380 });
  const sheet = useSpring("sheet");
  const out = useSpring("out");
  useOutside([ref, anchor], open, onClose);

  useLayoutEffect(() => {
    if (!open || !anchor.current) return;
    const r = placeOf(anchor.current);
    const w = width ?? Math.max(r.width, 200);
    const x = Math.min(Math.max(8, (align === "end") === (document.documentElement.dir === "rtl") ? r.left : r.right - w), r.W - w - 8);
    const up = place === "above" || r.bottom + 260 > r.H;
    // The menu never runs past the window's edge: it scrolls within the room on its side.
    setPos({ x, y: up ? r.H - r.top + 6 : r.bottom + 6, w, up, room: (up ? r.top : r.H - r.bottom) - 14 });
  }, [open, anchor, align, place, width]);

  useEffect(() => {
    if (!open) return;
    const first = ref.current?.querySelector<HTMLElement>('[aria-selected="true"], [role="menuitem"], [role="option"], input, button');
    first?.focus();
  }, [open]);

  const onKey = (e: RKeyboardEvent) => {
    if (e.key === "Escape" || e.key === "Tab") {
      // Escape closes only this popover, not the sheet it sits in.
      if (e.key === "Escape") (e.preventDefault(), e.stopPropagation());
      onClose();
      anchor.current?.focus();
      return;
    }
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp" && e.key !== "Home" && e.key !== "End") return;
    e.preventDefault();
    const items = [...(ref.current?.querySelectorAll<HTMLElement>('[role="menuitem"]:not([disabled]), [role="option"]') ?? [])];
    const i = items.indexOf(document.activeElement as HTMLElement);
    const n = e.key === "Home" ? 0 : e.key === "End" ? items.length - 1 : (i + (e.key === "ArrowDown" ? 1 : -1) + items.length) % items.length;
    items[n]?.focus();
  };

  return createPortal(
    <AnimatePresence>
      {open && (
        <motion.div
          ref={ref}
          role={role}
          aria-label={label}
          className="pop"
          onKeyDown={onKey}
          style={{ left: pos.x, width: pos.w, maxHeight: `min(380px, 70cqh, ${pos.room}px)`, ...(pos.up ? { bottom: pos.y } : { top: pos.y }), transformOrigin: pos.up ? "bottom" : "top" }}
          initial={{ opacity: 0, scale: 0.96, y: pos.up ? 4 : -4 }}
          animate={{ opacity: 1, scale: 1, y: 0, transition: sheet }}
          exit={{ opacity: 0, scale: 0.97, transition: out }}
        >
          {children}
        </motion.div>
      )}
    </AnimatePresence>,
    document.body,
  );
}

export function MenuItem({ icon, children, onSelect, trail, danger, disabled }: { icon?: IconName; children: ReactNode; onSelect: () => void; trail?: ReactNode; danger?: boolean; disabled?: boolean }) {
  return (
    <motion.button role="menuitem" className={cx("mi", danger && "danger")} onClick={onSelect} disabled={disabled} {...hoverable} whileTap={{ scale: 0.98 }}>
      {icon && <Icon name={icon} size={16} />}
      <span className="mi-t">{children}</span>
      {trail && <span className="mi-trail">{trail}</span>}
    </motion.button>
  );
}
export const MenuLine = () => <div className="mi-line" role="separator" />;

/* Select menu ------------------------------------------------------------ */

export function Select<T extends string>({ value, options, onChange, label, width }: { value: T; options: { value: T; label: string; hint?: string }[]; onChange: (v: T) => void; label: string; width?: number }) {
  const [open, setOpen] = useState(false);
  const btn = useRef<HTMLButtonElement>(null);
  const cur = options.find((o) => o.value === value);
  const close = useCallback(() => setOpen(false), []);
  return (
    <>
      <motion.button ref={btn} className="select" aria-haspopup="listbox" aria-expanded={open} aria-label={`${label}: ${cur?.label ?? "none"}`} onClick={() => setOpen((o) => !o)} whileTap={{ scale: 0.98 }} style={{ width }}>
        <span className="select-v">{cur?.label ?? t("Choose")}</span>
        <motion.span animate={{ rotate: open ? 180 : 0 }} className="select-chev">
          <Icon name="chevronDown" size={14} />
        </motion.span>
      </motion.button>
      <Popover anchor={btn} open={open} onClose={close} label={label} role="listbox">
        {options.map((o) => (
          <motion.button
            key={o.value}
            role="option"
            aria-selected={o.value === value}
            className="mi"
            onClick={() => {
              onChange(o.value);
              setOpen(false);
              btn.current?.focus();
            }}
            whileTap={{ scale: 0.98 }}
          >
            <span className="mi-t">
              {o.label}
              {o.hint && <small>{o.hint}</small>}
            </span>
            <span className="mi-check">{o.value === value && <Icon name="check" size={15} />}</span>
          </motion.button>
        ))}
      </Popover>
    </>
  );
}
