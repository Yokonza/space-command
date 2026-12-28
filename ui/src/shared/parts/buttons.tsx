import { useId, useRef, type ButtonHTMLAttributes, type KeyboardEvent as RKeyboardEvent, type Ref } from "react";
import { AnimatePresence, motion } from "motion/react";
import { Icon, hoverable, type IconName } from "../icons";
import { useSpring } from "../store";
import { cx } from "./cx";
import { num } from "../../lang";

/* Button --------------------------------------------------------------- */

type BtnProps = Omit<ButtonHTMLAttributes<HTMLButtonElement>, "onAnimationStart" | "onDrag" | "onDragStart" | "onDragEnd"> & {
  kind?: "primary" | "secondary" | "ghost" | "danger";
  size?: "sm" | "md" | "lg";
  icon?: IconName;
  busy?: boolean;
  ref?: Ref<HTMLButtonElement>;
};

export function Button({ kind = "secondary", size = "md", icon, busy, children, className, disabled, ...rest }: BtnProps) {
  const snap = useSpring("snap");
  return (
    <motion.button
      {...hoverable}
      whileTap={disabled || busy ? undefined : { scale: 0.965 }}
      transition={snap}
      className={cx("btn", `btn-${kind}`, `btn-${size}`, !children && "btn-icon", className)}
      disabled={disabled || busy}
      aria-busy={busy || undefined}
      {...rest}
    >
      <AnimatePresence initial={false} mode="popLayout">
        {busy ? (
          <motion.span key="b" className="spin" initial={{ opacity: 0, scale: 0.6 }} animate={{ opacity: 1, scale: 1 }} exit={{ opacity: 0, scale: 0.6 }} />
        ) : icon ? (
          <motion.span key="i" className="btn-ic" initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }}>
            <Icon name={icon} size={children ? (size === "sm" ? 16 : 18) : size === "sm" ? 17 : 20} />
          </motion.span>
        ) : null}
      </AnimatePresence>
      {children}
    </motion.button>
  );
}

/* Switch ---------------------------------------------------------------- */

export function Switch({ on, onChange, label, disabled }: { on: boolean; onChange: (v: boolean) => void; label: string; disabled?: boolean }) {
  const snap = useSpring("snap");
  return (
    <motion.button role="switch" aria-checked={on} aria-label={label} disabled={disabled} className={cx("switch", on && "on")} onClick={() => onChange(!on)} whileTap="press" initial={false}>
      <motion.span className="knob" layout transition={snap} variants={{ press: { width: 24 } }} />
    </motion.button>
  );
}

/* Segmented ------------------------------------------------------------- */

export function Segmented<T extends string>({ value, options, onChange, label, size = "md" }: { value: T; options: { value: T; label: string; icon?: IconName }[]; onChange: (v: T) => void; label: string; size?: "sm" | "md" }) {
  const id = useId();
  const glide = useSpring("glide");
  const refs = useRef<(HTMLButtonElement | null)[]>([]);
  const onKey = (e: RKeyboardEvent) => {
    const i = options.findIndex((o) => o.value === value);
    const d = e.key === "ArrowRight" || e.key === "ArrowDown" ? 1 : e.key === "ArrowLeft" || e.key === "ArrowUp" ? -1 : 0;
    if (!d) return;
    e.preventDefault();
    const n = (i + d + options.length) % options.length;
    onChange(options[n].value);
    refs.current[n]?.focus();
  };
  return (
    <div role="radiogroup" aria-label={label} className={cx("seg", `seg-${size}`)} onKeyDown={onKey}>
      {options.map((o, i) => {
        const on = o.value === value;
        return (
          <motion.button
            key={o.value}
            ref={(el) => {
              refs.current[i] = el;
            }}
            role="radio"
            aria-checked={on}
            tabIndex={on ? 0 : -1}
            className={cx("seg-item", on && "on")}
            onClick={() => onChange(o.value)}
            {...hoverable}
            whileTap={{ scale: 0.97 }}
          >
            {on && <motion.span layoutId={`seg-${id}`} className="seg-pill" transition={glide} />}
            {o.icon && <Icon name={o.icon} size={15} />}
            <span>{o.label}</span>
          </motion.button>
        );
      })}
    </div>
  );
}

/* Slider (native range: keyboard and screen readers for free) ------------- */

export function Slider({ value, min, max, step = 1, onChange, label, format = num }: { value: number; min: number; max: number; step?: number; onChange: (v: number) => void; label: string; format?: (v: number) => string }) {
  const pct = ((value - min) / (max - min)) * 100;
  return (
    <div className="slider">
      <input type="range" aria-label={label} aria-valuetext={format(value)} min={min} max={max} step={step} value={value} onChange={(e) => onChange(Number(e.target.value))} style={{ ["--p" as string]: `${pct}%` }} />
      <output className="slider-v">{format(value)}</output>
    </div>
  );
}
