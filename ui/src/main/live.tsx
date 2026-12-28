import { createContext, useContext, useEffect, useState, type ReactNode } from "react";
import { invoke, listen, listening, type Events, type Task } from "../shared/api";
import { replied } from "../lang";
import { addProof, type Proof } from "../shared/steps";

// What is happening right now, from app events. Shared by Home and Work.
export interface Live {
  tasks: Task[];
  reply: Events["reply"] | null;
  asking: Events["asking"];
  heard: Events["heard"] | null;
  mood: string;
  steps: Record<string, string[]>; // each task's steps as they arrive, step n at n - 1
  proof: Proof; // only for tasks whose events carry `proven`
  cards: (Events["card"] & { at: number })[]; // background agent jobs that finished, newest first
}
const Ctx = createContext<Live>({ tasks: [], reply: null, asking: null, heard: null, mood: "idle", steps: {}, proof: {}, cards: [] });
export const useLive = () => useContext(Ctx);

export function LiveProvider({ children }: { children: ReactNode }) {
  const [live, setLive] = useState<Live>({ tasks: [], reply: null, asking: null, heard: null, mood: "idle", steps: {}, proof: {}, cards: [] });
  useEffect(() => {
    const offs = [
      listen("task", (t) => setLive((l) => addTask(l, t))),
      listen("card", (c) => setLive((l) => ({ ...l, cards: [{ ...c, at: Date.now() }, ...l.cards].slice(0, 20) }))),
      listen("reply", (r) => setLive((l) => ({ ...l, reply: { ...r, text: replied(r) } }))),
      listen("asking", (asking) => setLive((l) => ({ ...l, asking }))),
      listen("heard", (heard) => setLive((l) => ({ ...l, heard }))),
      listen("forgotten", () => setLive((l) => {
        const tasks = l.tasks.filter((t) => t.status === "running" || t.status === "waiting");
        return tasks.length ? { ...l, tasks, cards: [] } : { ...l, tasks, cards: [], reply: null, heard: null, steps: {}, proof: {} };
      })),
      listen("mood", (m) => setLive((l) => ({ ...l, mood: m.mood }))),
    ];
    void listening().then(() => invoke("page_ready")).catch(() => {}); // what runs already
    return () => offs.forEach((o) => o());
  }, []);
  return <Ctx.Provider value={live}>{children}</Ctx.Provider>;
}

/** Tasks kept on the timeline; proof for older ones is dropped with them. */
export const KEEP = 30;
export function addTask(l: Live, t: Task): Live {
  const task = t.status === "done" ? { ...t, detail: "" } : t;
  const tasks = [task, ...l.tasks.filter((x) => x.id !== t.id)].slice(0, KEEP);
  const kept = <V,>(r: Record<string, V>) => Object.fromEntries(Object.entries(r).filter(([id]) => tasks.some((x) => x.id === id)));
  return { ...l, tasks, steps: kept(addStep(l.steps, t)), proof: kept(addProof(l.proof, t)) };
}

// A running step's detail names the step; later events for the same step update its words.
export function addStep(all: Record<string, string[]>, t: Task): Record<string, string[]> {
  if ((t.status !== "running" && t.status !== "waiting") || t.step < 1) return all;
  const list = [...(all[t.id] ?? [])];
  list[t.step - 1] = t.detail;
  return { ...all, [t.id]: list };
}
