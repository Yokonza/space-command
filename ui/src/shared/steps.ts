// Step marks for a task, shared by the app timeline and the bar.
// A step gets its tick only once Hands proved it; a step left behind without proof shows "sent"
// (a hollow dot). The final event's `outcome` (the value History stores) decides the last line.
import type { Check, Task } from "./api";
import { t as tr, said } from "../lang";

export type Mark = "run" | "ok" | "bad" | "stop" | "wait" | "sent";
export type Proof = Record<string, boolean[]>;
/** What is known of an end: a task on Home, a line of History, a receipt or one step of it. */
type End = Partial<Pick<Task, "status" | "outcome" | "detail" | "checks">>;

// Remembers which steps were proven; once true it stays true.
export function addProof(all: Proof, t: Task): Proof {
  if (t.proven === undefined || t.step < 1) return all;
  const list = [...(all[t.id] ?? [])];
  list[t.step - 1] = list[t.step - 1] || t.proven === true;
  return { ...all, [t.id]: list };
}

// The work ran but could not be checked against the request (outcome Unknown): the brain ends such a detail with
// "Please check." It is not a failure, so it shows a hollow dot and "Check it", not a red cross.
// The regex is the fallback for events without `outcome`.
const unsure = (t: End) => (t.outcome ? t.outcome === "Unknown" : t.status === "failed" && /Please check\.$/.test(t.detail ?? ""));

const MARK: Record<Check["status"], Mark> = { checked: "ok", not_checked: "sent", failed: "bad", not_done: "bad" };

/** The points at the end. The receipt's list when there is one, so points, word and count say the same; else the steps. */
export function endPoints(t: Task, list: string[], marks: Mark[]): { list: string[]; marks: Mark[] } {
  const c = t.checks ?? [];
  if (!c.length || t.outcome === "Canceled" || (t.status !== "done" && c.every((x) => x.status === "checked"))) return { list, marks };
  return { list: c.map((x) => said(x.effect)), marks: c.map((x) => MARK[x.status]) };
}

/** Tone and word for how it ended: the one source for Home, Recent, History, Work and the receipt. */
export function taskPill(t: End): ["ok" | "warn" | "bad" | "plain", string] {
  const seen = (s: Check["status"]) => !!t.checks?.some((c) => c.status === s);
  if (unsure(t)) return ["plain", tr("Check it")];
  if (t.outcome === "Canceled" || t.status === "stopped") return ["plain", tr("Stopped")];
  if (t.outcome === "Asked" || t.status === "asked") return ["plain", tr("Asked you")]; // a question back is not done
  // The app says "Partial" for partly done and for failed: only a checked part makes it partly done.
  if (t.outcome === "Partial" || t.status === "failed") return seen("checked") ? ["warn", tr("Partly done")] : ["bad", tr("Failed")];
  if (t.status !== "done" && !t.outcome) return ["plain", tr("Waiting")];
  if (seen("failed") || seen("not_done")) return ["plain", tr("Check it")]; // never "Done" beside a cross
  if (t.outcome === "Explained") return ["ok", tr("Answered")];
  return ["ok", seen("not_checked") ? tr("Done, not all checked") : tr("Done")];
}

export function stepMarks(task: Task, count: number, proof?: boolean[]): Mark[] {
  return Array.from({ length: count }, (_, i) => {
    if (proof?.[i]) return "ok";
    // past steps (or any step once done); i > step - 1 only happens if steps came out of order
    if (task.status === "done" || i !== task.step - 1) return "sent";
    return task.status === "running" ? "run" : task.status === "waiting" || task.status === "asked" ? "wait" : task.status === "failed" ? (unsure(task) ? "sent" : "bad") : "stop";
  });
}

export function doneLine(t: Task, marks: Mark[]) {
  if (t.outcome === "Explained") return tr("Answered.");
  if (t.outcome === "Canceled" || t.status === "stopped") return tr("Stopped.");
  if (t.checks?.length) return checkLine(t.checks, "Done. ");
  const ok = marks.filter((m) => m === "ok").length, n = marks.length;
  if (t.outcome === "Applied" || !ok) return tr("Done.");
  return ok === n ? tr("Done. {n} step checked.|Done. {n} steps checked.", { n }) : tr("Done. {ok} of {n} steps checked.", { ok, n });
}

export const checkWord: Record<Check["status"], string> = { checked: "checked", not_checked: "not checked", failed: "failed", not_done: "not done" }; // shown through t()

/** The receipt's list in one line: "3 of 3 checked." or the first thing not checked, "Save it - not checked: ...". */
export function checkLine(c: Check[], lead = "") {
  const bad = c.filter((x) => x.status !== "checked");
  if (!bad.length) return lead ? tr("Done. {n} of {n} checked.", { n: c.length }) : tr("{n} of {n} checked.", { n: c.length });
  const more = bad.length > 1 ? ` ${tr("({n} more)", { n: bad.length - 1 })}` : "";
  return `${said(bad[0].effect)} - ${tr(checkWord[bad[0].status])}: ${said(bad[0].seen)}${more}`;
}
