// Every icon is a few thin lines and one small sun, all in the ink of the words beside it. The sun does the moving, and it tells what the button does.
// A parent sets initial="rest" whileHover="hover" whileFocus="hover" (see `hoverable`).
import { motion, type TargetAndTransition } from "motion/react";
import { useMotionLevel } from "./store";

type P = [number, number];
/** d: the lines. sun: where it rests. run or grow: what it does on hover. m: what each line does. */
interface Def { d: string[]; sun: P; r?: number; run?: P[]; ms?: number; grow?: number[]; m?: Record<number, TargetAndTransition> }
const draw: TargetAndTransition = { pathLength: [0, 1], transition: { duration: 0.6 } };
const defs = {
  home: { d: ["M3 17.6c2.9-1.5 5.9-2.3 9-2.3s6.1.8 9 2.3", "M4.8 11.2 6.2 12M19.2 11.2 17.8 12M12 4.2v1.6"], sun: [12, 11.4], r: 2.5, run: [[12, 16.5], [12, 10.6], [12, 11.4]], m: { 1: { opacity: [0, 0, 1], transition: { duration: 0.6 } } } },
  connections: { d: ["M9.2 7.8H7.4a4.2 4.2 0 0 0 0 8.4h1.8", "M14.8 7.8h1.8a4.2 4.2 0 0 1 0 8.4h-1.8"], sun: [12, 12], run: [[7.4, 12], [16.6, 12], [12, 12]], m: { 0: { x: [0, -1.4, 0] }, 1: { x: [0, 1.4, 0] } } },
  work: { d: ["M4 18.4C6.4 8.8 17.6 8.8 20 18.4"], sun: [12, 11.2], run: [[4, 18.4], [7.2, 12.9], [12, 11.2], [16.8, 12.9], [20, 18.4], [12, 11.2]], ms: 1.1 },
  memory: { d: ["M7.4 4.2h9.2a1.6 1.6 0 0 1 1.6 1.6v12.4a1.6 1.6 0 0 1-1.6 1.6H7.4a1.6 1.6 0 0 1-1.6-1.6V5.8a1.6 1.6 0 0 1 1.6-1.6z", "M9.2 12.4h5.6M9.2 15.8h3.6"], sun: [10, 8.4], run: [[10, 8.4], [14.6, 8.4], [10, 8.4]], m: { 1: draw } },
  activity: { d: ["M7.2 5.7A8 8 0 1 1 4.6 9", "M12 8v4.2l2.7 1.7"], sun: [4.6, 9], run: [[4.6, 9], [5.7, 5.9], [12, 4], [19, 8.2], [19, 15.8], [12, 20], [5, 15.8], [4.6, 9]], ms: 1.1, m: { 1: { rotate: [0, 360], transition: { duration: 1.1 } } } },
  settings: { d: ["M4 8.2h7.2M18.8 8.2H20", "M4 15.8h1.2M12.8 15.8H20", "M9 13.6a2.2 2.2 0 1 0 0 4.4 2.2 2.2 0 0 0 0-4.4z"], sun: [15, 8.2], r: 2.1, run: [[15, 8.2], [8.6, 8.2], [15, 8.2]], ms: 0.9, m: { 2: { x: [0, 5.6, 0], transition: { duration: 0.9 } } } },
  mic: { d: ["M12 3.6a3 3 0 0 1 3 3v5a3 3 0 0 1-6 0v-5a3 3 0 0 1 3-3z", "M5.6 11.6a6.4 6.4 0 0 0 12.8 0M12 18v2.4"], sun: [12, 11.2], r: 1.4, run: [[12, 11.2], [12, 6.8], [12, 10], [12, 7.6], [12, 11.2]], ms: 0.9 },
  send: { d: ["M12 19.4V7.2", "M6.8 11.4 12 6.2l5.2 5.2"], sun: [12, 3.4], r: 1.3, run: [[12, 3.4], [12, -3], [12, 26], [12, 3.4]], ms: 0.55, m: { 0: { y: [0, -3, 0] }, 1: { y: [0, -3, 0] } } },
  stop: { d: ["M8 5.8h8a2.2 2.2 0 0 1 2.2 2.2v8a2.2 2.2 0 0 1-2.2 2.2H8A2.2 2.2 0 0 1 5.8 16V8A2.2 2.2 0 0 1 8 5.8z"], sun: [12, 12], r: 2, grow: [1, 0.5, 1.35, 1] },
  pause: { d: ["M8.4 6v12", "M15.6 6v12"], sun: [12, 12], r: 1.3, run: [[12, 6.5], [12, 17.5], [12, 12]] },
  play: { d: ["M8 5.6v12.8L18.6 12z"], sun: [11.4, 12], r: 1.5, run: [[8.5, 12], [16, 12], [11.4, 12]] },
  search: { d: ["M10.8 4.6a6.2 6.2 0 1 0 0 12.4 6.2 6.2 0 0 0 0-12.4z", "m15.4 15.4 4.2 4.2"], sun: [10.8, 10.8], r: 1.5, run: [[10.8, 10.8], [8.2, 9.4], [12.6, 8], [13.4, 12.4], [10.8, 10.8]], ms: 0.9 },
  general: { d: ["M4 7h16M4 12h16M4 17h9"], sun: [17, 17], run: [[4, 17], [17, 17]], m: { 0: draw } },
  voice: { d: ["M5 10v4M9 7.5v9M15 7.5v9M19 10v4"], sun: [12, 12], run: [[12, 5], [12, 19], [12, 12]], m: { 0: { scaleY: [1, 1.4, 0.7, 1] } } },
  look: { d: ["M3.5 15.5a8.5 8.5 0 0 1 17 0", "M3 19h18"], sun: [6, 9.5], r: 2, run: [[3.5, 15.5], [6, 9.5], [12, 7], [18, 9.5], [20.5, 15.5], [6, 9.5]], ms: 1.1 },
  shield: { d: ["M12 3.8 5.2 6.2v5.3c0 4.2 2.8 7.2 6.8 8.7 4-1.5 6.8-4.5 6.8-8.7V6.2z"], sun: [12, 11.4], r: 1.9, grow: [1, 1.5, 1], m: { 0: draw } },
  lock: { d: ["M6.5 11h11v8.5h-11z", "M8.5 11V8.2a3.5 3.5 0 0 1 7 0V11"], sun: [12, 15.2], r: 1.5, grow: [1, 0.6, 1.2, 1], m: { 1: { y: [0, -2, 0] } } },
  limits: { d: ["M4 17a8.5 8.5 0 1 1 16 0", "m12 14 3.5-4.5"], sun: [12, 14], r: 1.6, grow: [1, 1.25, 1], m: { 1: { rotate: [-70, 20, 0] } } },
  apps: { d: ["M4.5 4.5h6v6h-6zM13.5 13.5h6v6h-6zM4.5 13.5h6v6h-6z"], sun: [16.5, 7.5], r: 2.2, run: [[7.5, 7.5], [7.5, 16.5], [16.5, 16.5], [16.5, 7.5]] },
  model: { d: ["M12 4v4M12 16v4M4 12h4M16 12h4M6.4 6.4l2.8 2.8M14.8 14.8l2.8 2.8M17.6 6.4l-2.8 2.8M9.2 14.8l-2.8 2.8"], sun: [12, 12], r: 2.3, grow: [1, 0.6, 1.25, 1], m: { 0: { rotate: [0, 45] } } },
  agents: { d: ["M12 3.8 19.2 8v8L12 20.2 4.8 16V8z"], sun: [12, 12], r: 2, run: [[12, 12], [12, 6.5], [17, 14.8], [7, 14.8], [12, 12]], ms: 1 },
  receipt: { d: ["M6.5 4h11v16l-2.7-1.6L12 20l-2.8-1.6L6.5 20z", "M9.5 12.5h5"], sun: [10.2, 8.8], r: 1.2, run: [[10.2, 8.8], [14, 8.8], [10.2, 8.8]], m: { 1: draw } },
  plus: { d: ["M12 6v3.5M12 14.5V18M6 12h3.5M14.5 12H18"], sun: [12, 12], r: 1.5, grow: [1, 1.6, 1], m: { 0: { rotate: [0, 90] } } },
  close: { d: ["m7 7 10 10M17 7 7 17"], sun: [12, 12], r: 0 },
  check: { d: ["m5.5 12.5 4.3 4.3L18.5 8"], sun: [18.5, 8], r: 1.3, run: [[5.5, 12.5], [9.8, 16.8], [18.5, 8]], m: { 0: draw } },
  more: { d: ["M6 10.9a1.1 1.1 0 1 0 0 2.2 1.1 1.1 0 0 0 0-2.2zM18 10.9a1.1 1.1 0 1 0 0 2.2 1.1 1.1 0 0 0 0-2.2z"], sun: [12, 12], r: 1.4, run: [[6, 12], [18, 12], [12, 12]] },
  routines: { d: ["M18.9 9.2A7.6 7.6 0 0 0 5 9.4M5.1 14.8A7.6 7.6 0 0 0 19 14.6", "M5 5.6v3.8h3.8M19 18.4v-3.8h-3.8"], sun: [12, 12], m: { 0: { rotate: [0, 180] }, 1: { rotate: [0, 180] } }, grow: [1, 0.7, 1.2, 1] },
  undo: { d: ["M8.4 5 4.6 8.8l3.8 3.8", "M4.8 8.8h8.9a5 5 0 0 1 0 10H9"], sun: [6.2, 18.8], r: 1.4, run: [[6.2, 18.8], [16, 18.6], [18.2, 13.8], [13, 8.8], [6.2, 18.8]], ms: 0.9 },
  waiting: { d: ["M7 4h10M7 20h10", "M8 4c0 5 8 4.8 8 8s-8 3-8 8M16 4c0 5-8 4.8-8 8s8 3 8 8"], sun: [12, 17.2], r: 1.5, run: [[12, 7], [12, 12], [12, 17.2]] },
  history: { d: ["M12 4a8 8 0 1 0 8 8", "M12 8v4.2l2.7 1.7"], sun: [17.7, 6.3], run: [[12, 4], [4, 12], [12, 20], [20, 12], [17.7, 6.3]], ms: 1.1 },
  speed: { d: ["M4 17a8.5 8.5 0 1 1 16 0", "m12 14 3.5-4.5"], sun: [12, 14], r: 1.6, grow: [1, 1.25, 1], m: { 1: { rotate: [-70, 20, 0] } } },
  cost: { d: ["M4.5 7.5h15v9h-15z", "M7.6 12h.01M16.4 12h.01"], sun: [12, 12], r: 2.1, grow: [1, 0.6, 1.25, 1] },
  character: { d: ["M3.4 14.4C3.4 9.6 7.2 6 12 6s8.6 3.6 8.6 8.4c0 2.5-3.8 3.9-8.6 3.9s-8.6-1.4-8.6-3.9z", "M9.4 10.8v3M14.6 10.8v3"], sun: [18.6, 4.8], r: 1.4, run: [[18.6, 4.8], [5.4, 4.8], [18.6, 4.8]], ms: 1, m: { 1: { scaleY: [1, 0.15, 1] } } },
  keyboard: { d: ["M5.2 6.5h13.6A2.2 2.2 0 0 1 21 8.7v6.6a2.2 2.2 0 0 1-2.2 2.2H5.2A2.2 2.2 0 0 1 3 15.3V8.7a2.2 2.2 0 0 1 2.2-2.2z", "M8.5 14.3h7M7 10.2h.01M17 10.2h.01"], sun: [12, 10.2], r: 1.3, run: [[7, 10.2], [17, 10.2], [12, 10.2]] },
  about: { d: ["M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16z", "M12 11.6v4.2"], sun: [12, 8.2], r: 1.3, run: [[12, 8.2], [12, 6.4], [12, 8.2]] },
  help: { d: ["M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16z", "M9.8 9.7a2.25 2.25 0 0 1 4.4.7c0 1.5-2.2 1.8-2.2 3.1"], sun: [12, 16.3], r: 1.2, grow: [1, 1.5, 1] },
  download: { d: ["M12 4.2v10M7.6 10.2 12 14.6l4.4-4.4"], sun: [12, 19], r: 1.6, run: [[12, 14], [12, 19]], m: { 0: { y: [0, 2.5, 0] } } },
  eye: { d: ["M2.8 12S6.2 6 12 6s9.2 6 9.2 6-3.4 6-9.2 6-9.2-6-9.2-6z"], sun: [12, 12], r: 2.3, run: [[12, 12], [9.5, 12], [14.5, 12], [12, 12]], ms: 0.9 },
  eyeOff: { d: ["M2.8 12S6.2 6 12 6s9.2 6 9.2 6-3.4 6-9.2 6-9.2-6-9.2-6z", "M5 19 19 5"], sun: [12, 12], r: 0 },
  key: { d: ["M8 11.5a4 4 0 1 0 0 8 4 4 0 0 0 0-8z", "m11 12.6 8.2-8.2M16 7.6l2.6 2.6"], sun: [8, 15.5], r: 1.5, grow: [1, 1.35, 1], m: { 1: { rotate: [0, 10, 0] } } },
  folder: { d: ["M3.8 8.2A1.7 1.7 0 0 1 5.5 6.5h3.7l2 2h7.3a1.7 1.7 0 0 1 1.7 1.7v6.6a1.7 1.7 0 0 1-1.7 1.7h-13a1.7 1.7 0 0 1-1.7-1.7z"], sun: [12, 13.3], r: 1.6, run: [[12, 5], [12, 13.3]] },
  trash: { d: ["m6.8 8.5.9 10.3a1.3 1.3 0 0 0 1.3 1.2h6a1.3 1.3 0 0 0 1.3-1.2l.9-10.3", "M5 8.5h14M9.6 6.2h4.8"], sun: [12, 14], r: 1.5, run: [[12, 2], [12, 14]], m: { 1: { y: [0, -2, 0] } } },
  external: { d: ["M10.5 6H7.2A2.2 2.2 0 0 0 5 8.2v8.6A2.2 2.2 0 0 0 7.2 19h8.6a2.2 2.2 0 0 0 2.2-2.2v-3.3", "m11.5 12.5 4.6-4.6"], sun: [18.3, 5.7], r: 1.6, run: [[11.5, 12.5], [18.3, 5.7]] },
  chevronRight: { d: ["m10 6.5 5.5 5.5-5.5 5.5"], sun: [0, 0], r: 0, m: { 0: { x: [0, 2, 0] } } },
  chevronLeft: { d: ["M14 6.5 8.5 12l5.5 5.5"], sun: [0, 0], r: 0, m: { 0: { x: [0, -2, 0] } } },
  chevronDown: { d: ["m6.5 9.8 5.5 5.5 5.5-5.5"], sun: [0, 0], r: 0 },
  grid: { d: ["M4.5 4.5h6v6h-6zM13.5 13.5h6v6h-6zM4.5 13.5h6v6h-6zM13.5 4.5h6v6h-6z"], sun: [0, 0], r: 0 },
  list: { d: ["M9 6.5h11M9 12h11M9 17.5h11M4.5 6.5h.01M4.5 17.5h.01"], sun: [4.5, 12], r: 1.3, run: [[4.5, 6.5], [4.5, 17.5], [4.5, 12]] },
  globe: { d: ["M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16z", "M4 12h16M12 4c-2.3 2.4-3.3 5-3.3 8s1 5.6 3.3 8c2.3-2.4 3.3-5 3.3-8S14.3 6.4 12 4z"], sun: [12, 12], r: 1.5, run: [[4, 12], [20, 12], [12, 12]], ms: 1 },
  chip: { d: ["M7.5 7.5h9v9h-9z", "M10 4.5v3M14 4.5v3M10 16.5v3M14 16.5v3M4.5 10h3M4.5 14h3M16.5 10h3M16.5 14h3"], sun: [12, 12], r: 1.8, grow: [1, 0.6, 1.25, 1] },
} satisfies Record<string, Def>;
export type IconName = keyof typeof defs;
export const hoverable = { initial: "rest", animate: "rest", whileHover: "hover", whileFocus: "hover" } as const;

// Arrows that mean forward and back turn round where the text runs from the right.
const TURN: Partial<Record<IconName, IconName>> = { chevronLeft: "chevronRight", chevronRight: "chevronLeft" };
export function Icon({ name, size = 18 }: { name: IconName; size?: number }) {
  const off = useMotionLevel() === "off";
  const i: Def = defs[(document.documentElement.dir === "rtl" && TURN[name]) || name], ms = i.ms ?? 0.6;
  return (
    <motion.svg inherit={!off} width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={1.5} strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" focusable="false" style={{ flex: "none", overflow: "visible" }}>
      {i.d.map((d, n) => (
        <motion.path key={n} d={d} style={{ transformOrigin: "center", transformBox: "view-box" }} variants={{ rest: { x: 0, y: 0, rotate: 0, scaleY: 1, opacity: 1, pathLength: 1 }, hover: i.m?.[n] ? { transition: { duration: ms }, ...i.m[n] } : {} }} />
      ))}
      {i.r !== 0 && (
        <motion.circle className="sun" cx={i.sun[0]} cy={i.sun[1]} r={i.r ?? 1.7} stroke={name === "more" ? undefined : "none"} strokeWidth={0.9} initial={false} style={{ transformBox: "fill-box", transformOrigin: "center" }} variants={{ rest: { cx: i.sun[0], cy: i.sun[1], scale: 1 }, hover: i.run ? { cx: i.run.map((p) => p[0]), cy: i.run.map((p) => p[1]), transition: { duration: ms, ease: "easeInOut" } } : { scale: i.grow ?? 1, transition: { duration: ms } } }} />
      )}
    </motion.svg>
  );
}
