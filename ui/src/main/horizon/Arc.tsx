// The five pages stand on the sun's path over the curve of the world. The first light of dawn lies on the curve over the one that is open.
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { motion, useMotionValue, useSpring as useFollow, useTransform } from "motion/react";
import { Icon, hoverable, type IconName } from "../../shared/icons";
import { useMotionLevel } from "../../shared/store";
import { t } from "../../lang";

const R = 2100, yOf = (x: number) => R - Math.sqrt(R * R - x * x), turn = (x: number) => (Math.asin(x / R) * 180) / Math.PI;

export function Arc<P extends string>({ places, page, go, W }: { places: { id: P; label: string; icon: IconName }[]; page: P; go: (p: P) => void; W: number }) {
  const nav = useRef<HTMLElement>(null);
  const [need, setNeed] = useState(0); // the widest word with its icon, in this language
  const names = places.map((p) => t(p.label)).join();
  useLayoutEffect(() => setNeed(Math.max(0, ...[...(nav.current?.querySelectorAll(".arc-w") ?? [])].map((b) => (b as HTMLElement).offsetWidth))), [names]);
  const most = (W - 24) / places.length, small = W > 0 && need > most, step = Math.floor(small ? Math.min(most, 104) : Math.max(need + 6, Math.min(135, most))); // whole pixels: no gap between two columns
  const rtl = document.documentElement.dir === "rtl", x = (i: number) => (i - (places.length - 1) / 2) * step * (rtl ? -1 : 1);
  const now = places.findIndex((p) => p.id === page), S = step * 2.67;
  const calm = useMotionLevel() !== "full";
  const to = useMotionValue(x(now)), roll = useFollow(to, { stiffness: 130, damping: 20, mass: 0.9 }), at = calm ? to : roll, high = useTransform(at, yOf), lean = useTransform(at, turn);
  useEffect(() => to.set(x(now)), [now, step, rtl]);

  const onKey = (e: React.KeyboardEvent) => {
    const d = e.key === "ArrowDown" || e.key === (rtl ? "ArrowLeft" : "ArrowRight") ? 1 : e.key === "ArrowUp" || e.key === (rtl ? "ArrowRight" : "ArrowLeft") ? -1 : 0;
    if (!d) return;
    e.preventDefault();
    const n = places[(now + d + places.length) % places.length];
    go(n.id);
    document.getElementById(`nav-${n.id}`)?.focus();
  };
  return (
    <nav ref={nav} className="arc side" aria-label={t("Main")} onKeyDown={onKey} style={{ width: S * 2, marginLeft: -S }}>
      <svg viewBox={`${-S} -20 ${S * 2} 80`} width={S * 2} height="80" aria-hidden="true">
        <defs>
          <linearGradient id="arc-fade">
            <stop offset="0" stopColor="currentColor" stopOpacity="0" />
            <stop offset=".2" stopColor="currentColor" stopOpacity=".55" />
            <stop offset=".8" stopColor="currentColor" stopOpacity=".55" />
            <stop offset="1" stopColor="currentColor" stopOpacity="0" />
          </linearGradient>
        </defs>
        <path d={`M${-S} ${yOf(S)}A${R} ${R} 0 0 1 ${S} ${yOf(S)}`} fill="none" stroke="url(#arc-fade)" strokeWidth="1.2" />
        {/* a thin sickle of light that lies on the curve */}
        <motion.g style={{ x: at, y: high, rotate: lean }}>
          <path className="arc-light" d="M-36 .5Q0 -8 36 .5Q0 -1 -36 .5z" />
        </motion.g>
      </svg>
      {places.map((p, i) => (
        <motion.button type="button" key={p.id} id={`nav-${p.id}`} className="arc-c" aria-current={p.id === page ? "page" : undefined} aria-label={t(p.label)} title={small ? t(p.label) : undefined} style={{ left: S + x(i) - step / 2, width: step }} onClick={() => go(p.id)} {...hoverable} whileTap="tap">
          <motion.span className={`arc-b ${p.id === page ? "on" : ""}`} style={{ top: 34 + yOf(x(i)), x: "-50%", rotate: turn(x(i)) }} variants={{ rest: { scale: 1 }, hover: { scale: 1 }, tap: { scale: 0.95 } }}>
            <Icon name={p.icon} size={20} />
            {!small && <span className="nav-t">{t(p.label)}</span>}
          </motion.span>
        </motion.button>
      ))}
      {/* the widest word decides the distance, drawn or not */}
      <span className="arc-m" aria-hidden="true">
        {places.map((p) => (
          <span key={p.id} className="arc-b arc-w on">
            <i />
            {t(p.label)}
          </span>
        ))}
      </span>
    </nav>
  );
}
