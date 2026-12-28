import { describe, expect, it } from "vitest";
import { addStep, addTask, KEEP } from "./live";
import { addProof, doneLine, endPoints, stepMarks, taskPill } from "../shared/steps";
import type { Task } from "../shared/api";

const t = (status: Task["status"], step: number, detail = "x", proven?: boolean): Task => ({ id: "a", title: "T", status, step, steps: 3, detail, proven });

describe("task timeline", () => {
  it("adds each step as it starts and ticks the ones before it", () => {
    let s = addStep({}, t("running", 1, "Reading"));
    s = addStep(s, t("running", 2, "Looking"));
    s = addStep(s, t("running", 2, "Looking closer"));
    expect(s.a).toEqual(["Reading", "Looking closer"]);
    expect(stepMarks(t("running", 2), 2)).toEqual(["sent", "run"]);
    expect(addStep(s, t("done", 3))).toBe(s);
  });
  it("ends differently for done, failed and stopped", () => {
    expect(stepMarks(t("done", 2), 2)).toEqual(["sent", "sent"]);
    expect(stepMarks(t("failed", 2), 2)).toEqual(["sent", "bad"]);
    expect(stepMarks(t("stopped", 2), 2)).toEqual(["sent", "stop"]);
  });
  it("waits for proven when the app reports it", () => {
    let p = addProof({}, t("running", 1, "x", false));
    p = addProof(p, t("running", 2, "x", false));
    expect(stepMarks(t("running", 2), 2, p.a)).toEqual(["sent", "run"]);
    p = addProof(p, t("running", 2, "x", true));
    p = addProof(p, t("running", 2, "x", false)); // proof is never taken back
    expect(stepMarks(t("running", 2), 2, p.a)).toEqual(["sent", "ok"]);
    const end = stepMarks(t("done", 2), 2, p.a);
    expect(doneLine(t("done", 2), end)).toBe("Done. 1 of 2 steps checked.");
    expect(addProof(p, t("running", 3))).toBe(p); // no field: nothing changes
  });

  it("work that ran but could not be checked asks the person to check, not Failed", () => {
    const unchecked = t("failed", 2, "Hands checked each step, but I cannot check that this is what you asked. Please check.");
    expect(taskPill(unchecked)).toEqual(["plain", "Check it"]);
    expect(stepMarks(unchecked, 2)).toEqual(["sent", "sent"]);
    expect(taskPill(t("failed", 2, "Hands refused to start: busy"))).toEqual(["bad", "Failed"]);
    expect(taskPill({ ...t("asked", 0, "Which window do you mean?"), outcome: "Explained" })).toEqual(["plain", "Asked you"]);
  });

  it("B14: the outcome decides the last line, and only proof ticks a step", () => {
    const end = (outcome: string, proof?: boolean[], status: Task["status"] = "done") => {
      const task = { ...t(status, 3), outcome };
      return doneLine(task, stepMarks(task, 3, proof));
    };
    expect(end("Explained")).toBe("Answered.");
    expect(end("Canceled", undefined, "stopped")).toBe("Stopped.");
    expect(end("Applied")).toBe("Done.");
    expect(end("Verified")).toBe("Done."); // no proof events at all: never "3 steps checked"
    expect(end("Verified", [true, false, true])).toBe("Done. 2 of 3 steps checked.");
    expect(end("Verified", [true, true, true])).toBe("Done. 3 steps checked.");
    expect(stepMarks(t("done", 3), 3)).not.toContain("ok");
    expect(taskPill({ ...t("failed", 2, "no regex here"), outcome: "Unknown" })).toEqual(["plain", "Check it"]);
    expect(taskPill({ ...t("done", 2), outcome: "Explained" })).toEqual(["ok", "Answered"]);
  });

  it("at the end the points, the word and the count come from one source", () => {
    const check = (status: "checked" | "not_checked" | "failed") => ({ effect: "Photos moved", seen: "48 files", status });
    const end = (status: Task["status"], checks: ReturnType<typeof check>[], outcome = "Verified") => {
      const task = { ...t(status, 4), outcome, checks };
      const p = endPoints(task, ["a", "b", "c", "d"], stepMarks(task, 4, [true, true, false, true]));
      return [taskPill(task)[1], p.marks.join(), p.list.length, doneLine(task, p.marks)];
    };
    expect(end("done", [check("checked")])).toEqual(["Done", "ok", 1, "Done. 1 of 1 checked."]); // not three suns and a ring
    expect(end("done", [check("checked"), check("not_checked")])).toEqual(["Done, not all checked", "ok,sent", 2, "Photos moved - not checked: 48 files"]);
    expect(end("done", [check("failed")])[0]).toBe("Check it"); // never "Done" beside a cross
    expect(end("done", [])).toEqual(["Done", "ok,ok,sent,ok", 4, "Done. 3 of 4 steps checked."]);
    expect(end("failed", [check("checked")], "Partial")[1]).toBe("ok,ok,sent,ok"); // a failed task never shows only suns
    expect(stepMarks(t("asked", 2), 2)).toEqual(["sent", "wait"]); // a question back was not stopped
  });

  it("keeps a finished task's status in its pill, not its detail", () => {
    const done = { ...t("done", 3, "Verified"), outcome: "Verified" };
    const state = addTask({ tasks: [], steps: {}, proof: {} } as unknown as Parameters<typeof addTask>[0], done);
    expect(state.tasks[0].detail).toBe("");
    expect(taskPill(state.tasks[0])).toEqual(["ok", "Done"]);
  });

  it("B23: proof is kept only for tasks still on the timeline", () => {
    let l = { tasks: [], steps: {}, proof: {} } as unknown as Parameters<typeof addTask>[0];
    for (let i = 0; i < 250; i++) l = addTask(l, { ...t("running", 1, "x", true), id: `t${i}` });
    expect(l.tasks).toHaveLength(KEEP);
    expect(Object.keys(l.proof)).toHaveLength(KEEP);
    // Review 8b: step words go with their task too.
    expect(Object.keys(l.steps)).toHaveLength(KEEP);
  });
});
