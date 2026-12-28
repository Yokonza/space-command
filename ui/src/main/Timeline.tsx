// The running task as a small living timeline: each step slides in, gets its tick when Hands proved
// it (or, if the app sends no proof field, when the next one starts), and a finished task folds into a
// receipt line. Failed ends on a red cross, stopped on a grey square.
import { useEffect, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import type { Task } from "../shared/api";
import { Icon } from "../shared/icons";
import { useSpring } from "../shared/store";
import { useLive } from "./live";
import { doneLine, stepMarks, type Mark } from "../shared/steps";
import { said, t as tr } from "../lang";

export function MarkIcon({ m }: { m: Mark }) {
  return (
    <span className={`tl-m ${m}`} aria-hidden="true">
      <svg width="16" height="16" viewBox="0 0 16 16">
        {m === "ok" && <motion.path d="M4.5 8.2l2.3 2.3 4.7-4.8" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" initial={{ pathLength: 0 }} animate={{ pathLength: 1 }} transition={{ duration: 0.28, ease: [0.3, 0.7, 0.2, 1] }} />}
        {m === "bad" && <path d="M5.5 5.5l5 5M10.5 5.5l-5 5" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" />}
        {m === "stop" && <rect x="5" y="5" width="6" height="6" rx="1.5" fill="currentColor" />}
        {m === "sent" && <circle cx="8" cy="8" r="3" fill="none" stroke="currentColor" strokeWidth="1.6" />}
        {m === "wait" && <path d="M8 4.5v4M8 11v.01" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" />}
      </svg>
    </span>
  );
}

const WORD: Record<Mark, string> = { run: "working", ok: "checked", bad: "failed", stop: "stopped", wait: "waiting for you", sent: "done, not checked" }; // shown through t()

export function Timeline({ task, onReceipt }: { task: Task; onReceipt?: () => void }) {
  const { steps, proof } = useLive();
  const glide = useSpring("glide");
  const list = Array.from(steps[task.id] ?? [], (t, i) => t ?? tr("Step {n}", { n: i + 1 }));
  const marks = stepMarks(task, list.length, proof[task.id]);
  const [folded, setFolded] = useState(task.status === "done");
  useEffect(() => {
    if (task.status !== "done") return setFolded(false);
    const t = setTimeout(() => setFolded(true), 900); // let the last tick land first
    return () => clearTimeout(t);
  }, [task.status]);

  return (
    <AnimatePresence initial={false} mode="popLayout">
      {!folded ? (
        <motion.ol key="tl" className="tl" aria-label={tr("Steps")} exit={{ opacity: 0, scaleY: 0.4, transition: { duration: 0.2 } }} style={{ originY: 0 }}>
          <AnimatePresence initial={false}>
            {list.map((t, i) => (
              <motion.li key={i} layout="position" className={`tl-i ${marks[i]}`} initial={{ opacity: 0, x: -12 }} animate={{ opacity: 1, x: 0, transition: glide }}>
                <MarkIcon m={marks[i]} />
                <span className="tl-t">{said(t)}</span>
                <span className="sr-only">, {tr(WORD[marks[i]])}</span>
              </motion.li>
            ))}
          </AnimatePresence>
        </motion.ol>
      ) : (
        <motion.button key="rc" className="tl-receipt" onClick={onReceipt} disabled={!onReceipt} initial={{ opacity: 0, y: -8, scaleY: 0.7 }} animate={{ opacity: 1, y: 0, scaleY: 1, transition: glide }} style={{ originY: 0 }}>
          <Icon name="receipt" size={15} />
          <span>{doneLine(task, marks)}</span>
          {onReceipt && <span className="tl-open">{tr("Receipt")}</span>}
        </motion.button>
      )}
    </AnimatePresence>
  );
}
