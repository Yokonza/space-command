// A running task: the sun's light runs along the way behind the ship, and each step has its point.
import { useLayoutEffect, useRef, useState } from "react";
import { motion } from "motion/react";
import type { Task } from "../../shared/api";
import { useMotionLevel } from "../../shared/store";
import { stepMarks, type Mark } from "../../shared/steps";
import { said, t as tr } from "../../lang";
import { useLive } from "../live";
import { along, apart, point, spots, type Way } from "./course";

export const WORD: Record<Mark, string> = { run: "working", ok: "checked", bad: "failed", stop: "stopped", wait: "waiting for you", sent: "done, not checked" }; // shown through t()

/** The task's steps in words with their marks. */
export function useSteps(task: Task | undefined) {
  const { steps, proof } = useLive();
  const list = Array.from((task && steps[task.id]) ?? [], (t, i) => said(t ?? tr("Step {n}", { n: i + 1 })));
  return { list, marks: task ? stepMarks(task, list.length, proof[task.id]) : [] };
}

export function Flight({ task, w, W, H, known }: { task: Task; w: Way; W: number; H: number; known: boolean }) {
  const full = useMotionLevel() === "full";
  const { list, marks } = useSteps(task);
  const now = Math.max(task.step, 1), n = known ? Math.max(task.steps, now) : now;
  const at = (k: number) => point(w, along(k, task.steps, known)), x = (k: number) => at(k)[0];
  const all = Array.from({ length: n }, (_, i) => i + 1);
  const [pick, setPick] = useState<number | null>(null), named = pick && pick <= list.length ? pick : null; // under the pointer, or chosen with the arrow keys
  const points = [...new Set([...apart(all, now, x, 24), ...(named ? [named] : [])])];
  // The words' own sizes decide which of them fit.
  const ol = useRef<HTMLOListElement>(null), [sizes, setSizes] = useState<[number, number][]>([]);
  useLayoutEffect(() => {
    const read = [...ol.current!.children].map((e) => [(e as HTMLElement).offsetWidth, (e as HTMLElement).offsetHeight] as [number, number]);
    if (read.join() !== sizes.join()) setSizes(read);
  });
  const back = named ? [] : list.map((_, i) => i + 1).reverse(), order = [...new Set([...(named ? [named] : []), Math.min(now, list.length), ...back])].filter((k) => k > 0);
  const words = spots(w, W, order, at, (k) => sizes[k - 1] ?? [184, 40]);
  const onKey = (e: React.KeyboardEvent) => {
    const d = { ArrowLeft: -1, ArrowRight: 1, Home: -1e9, End: 1e9 }[e.key];
    if (!d) return;
    e.preventDefault();
    setPick(Math.max(1, Math.min(list.length, (named ?? now) + d * (x(2) < x(1) && Math.abs(d) === 1 ? -1 : 1))));
  };
  const d = `M${w.a}Q${w.c} ${w.b}`, spring = { type: "spring", stiffness: 210, damping: 27, mass: 0.9 } as const;
  return (
    <motion.div className="flight" initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0, transition: { duration: 0.3 } }}>
      <svg width={W} height={H} aria-hidden="true">
        <path d={d} className="course" />
        <motion.path d={d} className="trail" initial={{ pathLength: 0, pathSpacing: 2 }} animate={{ pathLength: along(now, task.steps, known), pathSpacing: 2 }} transition={{ duration: full ? 0.9 : 0, ease: [0.3, 0, 0.2, 1] }} />
        {points.map((k) => {
          const m = k > now ? "next" : (marks[k - 1] ?? "run"), [cx, cy] = at(k);
          return <motion.circle key={k} className={`way ${m} ${k === named ? "named" : ""}`} initial={{ r: 0, cx, cy }} animate={{ r: m === "next" ? 3 : 5, cx, cy }} transition={{ duration: full ? 0.5 : 0 }} />;
        })}
        {points.filter((k) => k <= list.length).map((k) => <circle key={k} className="way-hit" cx={x(k)} cy={at(k)[1]} r={12} onPointerEnter={() => setPick(k)} onPointerLeave={() => setPick(null)} />)}
      </svg>
      {/* one stop for the Tab key; the arrow keys go from step to step and name each one */}
      <ol ref={ol} aria-label={tr("Steps")} tabIndex={0} onKeyDown={onKey} onFocus={(e) => e.currentTarget.matches(":focus-visible") && setPick(now)} onBlur={() => setPick(null)}>
        {list.map((s, i) => {
          const k = i + 1, to = words.get(k), [px, py] = at(k), left = to?.left ?? px, top = to?.top ?? py + 18;
          return (
            <motion.li key={k} className={k === (named ?? now) ? "now" : ""} initial={{ opacity: 0, x: left, y: full ? top + 10 : top }} animate={{ opacity: to ? 1 : 0, x: left, y: top }} transition={full ? spring : { duration: 0 }}>
              {s}
              <span className={k === named ? "way-mark" : "sr-only"}>
                {k === named ? "" : ", "}
                {tr(WORD[marks[i]])}
              </span>
            </motion.li>
          );
        })}
      </ol>
    </motion.div>
  );
}

/** An ended task's way in small: every step a point with its true sign. */
export function Trail({ marks, list }: { marks: Mark[]; list: string[] }) {
  return (
    <ol className="points" aria-label={tr("Steps")}>
      {marks.map((m, i) => (
        <li key={i} className={`${m} ${marks.length > 16 && i < marks.length - 16 ? "sr-only" : ""}`} title={`${list[i]}, ${tr(WORD[m])}`}>
          <span className="sr-only">
            {list[i]}, {tr(WORD[m])}
          </span>
        </li>
      ))}
    </ol>
  );
}
