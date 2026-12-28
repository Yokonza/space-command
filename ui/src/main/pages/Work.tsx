import { Fragment, useEffect, useRef, useState } from "react";
import { motion } from "motion/react";
import { invoke, listen, type Check, type Receipt, type Recorded, type Routine, type RoutineField, type RoutineOpen, type RowsLook } from "../../shared/api";
import { Button, Empty, Loading, Field, Pill, Row, Segmented, Select, Swap, Sheet, Switch, useLater, useToast } from "../../shared/ui";
import { useLive } from "../live";
import { Timeline } from "../Timeline";
import { useDates } from "../../shared/store";
import { Page } from "../horizon/Page";
import "./pages.css";
import { checkWord, taskPill } from "../../shared/steps";
import { num, said, t as tr, usd } from "../../lang";
import Scheduled from "./Scheduled";

const checkTone: Record<Check["status"], "ok" | "warn" | "bad"> = { checked: "ok", not_checked: "warn", failed: "bad", not_done: "warn" };
/** How a request ended, in plain words. */
export function EndPill({ of }: { of: Parameters<typeof taskPill>[0] }) {
  const [tone, word] = taskPill(of);
  return <Pill tone={tone}>{word}</Pill>;
}

type Tab = "tasks" | "waiting" | "routines";

export default function Work() {
  const live = useLive();
  const [tab, setTab] = useState<Tab>(location.hash === "#work/rows" ? "routines" : live.asking ? "waiting" : "tasks");
  useEffect(() => listen("rows", () => setTab("routines")), []);
  return (
    <Page
      title={tr("Work")}
      sub={tr("What it is doing, what needs you, and your routines. What it did is in History.")}
      tools={
        <Segmented
          label={tr("Work")}
          value={tab}
          onChange={setTab}
          options={[
            { value: "tasks", label: tr("Tasks"), icon: "work" },
            { value: "waiting", label: live.asking ? tr("Waiting for you ({n})", { n: 1 }) : tr("Waiting for you"), icon: "waiting" },
            { value: "routines", label: tr("Routines"), icon: "routines" },
          ]}
        />
      }
    >
      <Swap k={tab}>
          {tab === "tasks" && (
            <>
              <Tasks />
              <Scheduled brief />
            </>
          )}
          {tab === "waiting" && <Waiting />}
          {tab === "routines" && <Routines />}
        </Swap>
    </Page>
  );
}

function Tasks() {
  const { tasks } = useLive();
  const [open, setOpen] = useState<string | null>(null);
  if (!tasks.length) return <Empty title={tr("Nothing running")} text={tr("Tasks you start from Home, the bar or your voice show up here with each step.")} action={<Button kind="primary" size="sm" onClick={() => (location.hash = "home")}>{tr("Start a task")}</Button>} />;
  return (
    <div className="list">
      {tasks.map((t) => (
        <div key={t.id} className={`card task ${t.status}`}>
          <div className="now-h">
            <div>
              <div className="now-t">{t.title}</div>
              <div className="faint now-d">{t.status === "running" ? tr("Step {step} of {steps} · {detail}", { step: t.step, steps: t.steps, detail: said(t.detail) }) : said(t.detail)}</div>
            </div>
            {t.status === "running" ? (
              <Button kind="danger" size="sm" icon="stop" onClick={() => invoke("stop")}>
                {tr("Stop")}
              </Button>
            ) : (
              <EndPill of={t} />
            )}
          </div>
          <Timeline task={t} onReceipt={() => setOpen(t.id)} />
        </div>
      ))}
      <ReceiptSheet task={open} onClose={() => setOpen(null)} />
    </div>
  );
}

function Waiting() {
  const { asking } = useLive();
  if (!asking) return <Empty title={tr("Nothing needs you")} text={tr("When it has a question, it waits here and on your screen. With Full access that is rare.")} />;
  return (
    <div className="card ask">
      <Pill tone="warn">{tr("Needs your answer")}</Pill>
      <h3 className="ask-t">{asking.title}</h3>
      <p className="muted">{tr("Answer in the window on your screen. It shows the exact step. No answer within 60 seconds means no.")}</p>
      <Button kind="danger" icon="stop" onClick={() => invoke("stop")}>
        {tr("Stop this task")}
      </Button>
    </div>
  );
}

/** Idea 8, teach by showing: record the person's own clicks and typing once, review, name the fields, save. */
export function ShowOnce({ onSaved }: { onSaved: () => void }) {
  const toast = useToast();
  const [phase, setPhase] = useState<"idle" | "recording" | "review">("idle");
  const [shown, setShown] = useState<Recorded | null>(null);
  const [names, setNames] = useState<string[]>([]);
  const [keep, setKeep] = useState<boolean[]>([]);
  const [name, setName] = useState("");
  const [taken, setTaken] = useState(""); // a name already in use: asked before it is replaced
  const [ready, setReady] = useState(false);
  // Review 9, rank 1: a recording lives only while this page shows its Stop. Coming back asks Hands, without ending
  // it, whether one is on, so the page shows what is true; going away ends it. What was shown waits in the app until
  // it is saved or discarded, so nothing is lost by a look at another page (A5).
  const review = (r: Recorded) => {
    setShown(r);
    setNames(r.fields.map((_, i) => tr("Text {n}", { n: i + 1 })));
    setKeep(r.fields.map(() => false));
    setPhase("review");
  };
  useEffect(() => {
    Promise.all([invoke("record_shown", {}), invoke("record_state", {})])
      .then(([r, on]) => (on ? setPhase("recording") : r && review(r)))
      .catch(() => {})
      .finally(() => setReady(true));
    return () => void invoke("record_end", {}).catch(() => {});
  }, []);
  const fail = (e: Error) => toast(e.message, "error");
  const start = () =>
    invoke("record", { on: true })
      .then(() => setPhase("recording"))
      .catch(fail);
  const stop = () =>
    invoke("record", { on: false })
      .then((r) => r && review(r))
      .catch(fail);
  const save = (replace: boolean) => {
    const n = name.trim();
    const fields = names.map((f, i) => f.trim() || tr("Text {n}", { n: i + 1 }));
    invoke("save_recording", replace ? { name: n, fields, keep, replace } : { name: n, fields, keep })
      .then(() => {
        toast(tr("Saved {name}.", { name: n }), "ok");
        setPhase("idle");
        setName("");
        setTaken("");
        onSaved();
      })
      .catch((e: Error) => (!replace && e.message.includes("already a routine") ? setTaken(n) : fail(e)));
  };
  if (phase === "idle")
    return (
      <div className="rc-save">
        <p className="faint">{tr("Do a job once while it watches. It saves what you click and type as a routine, never passwords.")}</p>
        <Button icon="routines" onClick={start} disabled={!ready}>
          {tr("Show me once")}
        </Button>
      </div>
    );
  if (phase === "recording")
    return (
      <div className="rc-save" role="status">
        <p>{tr("Recording. Do the job in its window, then come back and press Stop.")}</p>
        <Button onClick={stop}>{tr("Stop recording")}</Button>
      </div>
    );
  return (
    <div className="list" aria-label={tr("What you showed me")}>
      {!shown?.steps.length && <p>{tr("Nothing was recorded. Discard, then show me again.")}</p>}
      <ol className="steps">
        {shown?.steps.map((s, i) => (
          <li key={i}>
            <span className="step-n">{num(i + 1)}</span>
            <span className="step-t">{said(s)}</span>
          </li>
        ))}
      </ol>
      {shown?.left_out.map((w) => (
        <p key={w} className="faint">
          {said(w)}
        </p>
      ))}
      {shown?.fields.map((f, i) => (
        <div className="rc-save" key={i}>
          <Field label={tr('Name for "{name}"', { name: f })} value={names[i]} onChange={(v) => setNames((n) => n.map((x, j) => (j === i ? v : x)))} />
          <span className="rc-sw">
            <span aria-hidden="true">{tr("Keep ~ this text")}</span>
            <Switch label={tr('Keep "{name}" in the routine', { name: f })} on={keep[i]} onChange={(v) => setKeep((k) => k.map((x, j) => (j === i ? v : x)))} />
          </span>
        </div>
      ))}
      <p className="faint">{tr("A text you do not keep is asked for each time the routine runs.")}</p>
      <div className="rc-save">
        <Field label={tr("Routine name")} placeholder={tr("Name, for example Save my note")} value={name} onChange={setName} />
        <Button disabled={!name.trim() || !shown?.steps.length} onClick={() => save(false)}>
          {tr("Save")}
        </Button>
        <Button kind="ghost" onClick={() => (setPhase("idle"), void invoke("record_drop", {}).catch(() => {}))}>
          {tr("Discard")}
        </Button>
      </div>
      {!!taken && taken === name.trim() && (
        <div className="rc-save">
          <p className="faint">{tr("There is already a routine called {name}. Replace it, or choose another name.", { name: taken })}</p>
          <Button kind="ghost" onClick={() => save(true)}>
            {tr("Replace it")}
          </Button>
        </div>
      )}
    </div>
  );
}

export function Routines() {
  const dt = useDates();
  const toast = useToast();
  const later = useLater();
  const [all, setList] = useState<Routine[] | null>(null);
  const [gone, setGone] = useState<string[]>([]); // deleted, waiting out the Undo time
  const [editing, setEditing] = useState<string | null>(null);
  const [table, setTable] = useState<string | null>(null); // the routine whose table is chosen
  const [told, setTold] = useState<Record<string, string>>({}); // what Try it found, per routine
  const [failed, setFailed] = useState("");
  const load = () => invoke("routines").then((r) => (setList(r), setFailed("")), (e) => setFailed(e.message));
  useEffect(() => {
    load();
    // "run X for each row" was said, and the columns' names did not say which goes where.
    const asked = () => void invoke("rows_asked", {}).then((n) => n && setTable(n), () => {});
    asked();
    return listen("rows", asked);
  }, []);
  if (failed) return <Empty title={tr("Could not load routines")} text={said(failed)} action={<Button onClick={load}>{tr("Try again")}</Button>} />;
  if (!all) return <Loading text={tr("Loading")} />;
  const list = all.filter((r) => !gone.includes(r.name));
  const show = <ShowOnce onSaved={load} />;
  // A run that stopped is shown on its row (with the step), so the list is read again either way.
  const run = (cmd: "run_routine" | "continue_routine", name: string, from?: number) =>
    invoke(cmd, { name, from })
      .catch((e) => toast(e.message, "error"))
      .finally(load);
  const rows = (go: Promise<void>) => go.catch((e) => toast(e.message, "error")).finally(load);
  const tryIt = (name: string) =>
    invoke("try_routine", { name }).then(
      (t) => setTold((m) => ({ ...m, [name]: t })),
      (e) => toast(e.message, "error"),
    );
  // Show me once keeps its place either way: a new place would end its recording.
  if (!list.length)
    return (
      <div className="list">
        {show}
        <Empty icon="routines" title={tr("No routines yet")} text={tr("Show me a job once, or open a receipt and choose Save as routine, to run the same steps again later.")} />
      </div>
    );
  return (
    <div className="list routines">
      {show}
      {list.map((r) => (
        <Fragment key={r.name}>
        <Row
          as="div"
          icon="routines"
          title={r.name}
          detail={[
            tr("{n} step|{n} steps", { n: r.steps }),
            r.schedule && said(r.schedule),
            r.last_run && tr("last run {date}", { date: dt.date(r.last_run) }),
            r.stopped && (r.stopped.unsure ? tr("Step {step} may already be done. Look at the window, then choose.", { step: r.stopped.step }) : tr("Stopped at step {step}: {why}", { step: r.stopped.step, why: said(r.stopped.why) })),
            told[r.name] && said(told[r.name]),
          ]
            .filter(Boolean)
            .join(" · ")}
          trail={
            <>
              <Button kind="ghost" size="sm" aria-label={tr("Edit {name}", { name: r.name })} onClick={() => setEditing(r.name)}>
                {tr("Edit")}
              </Button>
              <Button kind="ghost" size="sm" icon="look" aria-label={`${tr("Try it")}: ${r.name}`} onClick={() => tryIt(r.name)}>
                {tr("Try it")}
              </Button>
              {r.stopped?.unsure && (
                <Button size="sm" onClick={() => run("continue_routine", r.name, r.stopped!.step + 1)}>
                  {tr("Go on after step {step}", { step: r.stopped.step })}
                </Button>
              )}
              {r.asks && !r.rows?.unsure && (
                <Button size="sm" aria-label={`${tr("For each row")}: ${r.name}`} onClick={() => setTable(r.name)}>
                  {tr("For each row")}
                </Button>
              )}
              {r.stopped ? (
                <Button size="sm" icon="play" onClick={() => run("continue_routine", r.name, r.stopped!.unsure ? r.stopped!.step : undefined)}>
                  {tr("Continue from step {step}", { step: r.stopped.step })}
                </Button>
              ) : (
                !r.rows?.unsure && (
                  <Button size="sm" icon="play" onClick={() => run("run_routine", r.name)}>
                    {tr("Run ~ this routine")}
                  </Button>
                )
              )}
              <Button
                kind="ghost"
                size="sm"
                icon="trash"
                aria-label={tr("Delete {name}", { name: r.name })}
                onClick={() => {
                  setGone((g) => [...g, r.name]);
                  later(tr("Deleted {name}.", { name: r.name }), () => invoke("delete_routine", { name: r.name }), () => setGone((g) => g.filter((x) => x !== r.name)));
                }}
              />
            </>
          }
        />
        {r.rows && (
          <div className="rc-save rows-left">
            <p>{r.rows.bad && !r.rows.unsure && `${tr("Stopped before row {n}.", { n: r.rows.bad })} `}{r.rows.unsure ? tr("Row {n} may already be done. Look at its window, then choose.", { n: r.rows.unsure }) : tr("{n} row is left|{n} rows are left", { n: r.rows.left })}</p>
            {r.rows.unsure ? (
              <>
                <Button size="sm" onClick={() => rows(invoke("row_choose", { name: r.name, done: true }))}>
                  {tr("Row {n} is done", { n: r.rows.unsure })}
                </Button>
                <Button size="sm" onClick={() => rows(invoke("row_choose", { name: r.name, done: false }))}>
                  {tr("Do row {n} again", { n: r.rows.unsure })}
                </Button>
              </>
            ) : (
              <Button size="sm" onClick={() => rows(invoke("rows_go_on", { name: r.name }))}>
                {tr("Do the rows left")}
              </Button>
            )}
            {r.rows.bad && !r.rows.unsure && (
              <Button size="sm" onClick={() => rows(invoke("row_leave", { name: r.name }))}>
                {tr("Leave row {n} out", { n: r.rows.bad })}
              </Button>
            )}
            <Button size="sm" onClick={() => rows(invoke("rows_end", { name: r.name }))}>
              {tr("End this list")}
            </Button>
          </div>
        )}
        </Fragment>
      ))}
      <RoutineSheet name={editing} onClose={() => setEditing(null)} onSaved={load} />
      <RowsSheet name={table} onClose={() => setTable(null)} onEnd={load} />
    </div>
  );
}

/** A table's file as text: Excel writes UTF-8, UTF-16 or, for an older .csv, the Western Windows letters. */
export async function fileText(f: Blob) {
  const b = new Uint8Array(await f.arrayBuffer());
  if (b[0] === 0xff && b[1] === 0xfe) return new TextDecoder("utf-16le").decode(b);
  try {
    return new TextDecoder("utf-8", { fatal: true }).decode(b);
  } catch {
    return new TextDecoder("windows-1252").decode(b);
  }
}

/** A8: a routine once for each row of a table. What is copied is read when the sheet opens; nothing runs before Start. */
function RowsSheet({ name, onClose, onEnd }: { name: string | null; onClose: () => void; onEnd: () => void }) {
  const toast = useToast();
  const [look, setLook] = useState<RowsLook | null>(null);
  const [why, setWhy] = useState(""); // no table yet
  const [again, setAgain] = useState(false);
  const file = useRef<HTMLInputElement>(null);
  const read = (more: { text?: string; head?: boolean; map?: (number | null)[] } = {}) =>
    invoke("rows_look", { name: name!, ...more }).then((l) => (setLook(l), setWhy("")), (e) => (setLook(null), setWhy(e.message)));
  useEffect(() => {
    setLook(null);
    setWhy("");
    setAgain(false);
    if (name) void read();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [name]);
  const column = (i: number) => look!.columns[i].name || tr("Column {n}", { n: i + 1 });
  // All done before: the one button does them again.
  const over = !!look?.done && look.done === look.rows;
  const dates = useDates();
  const start = () => {
    invoke("rows_start", { name: name!, text: look!.text, head: look!.head, map: look!.map as number[], again: again || over })
      .catch((e) => toast(e.message, "error"))
      .finally(onEnd);
    onClose();
  };
  const ready = look?.map.every((c) => c !== null) && look.rows > (again || over ? 0 : look.done);
  return (
    <Sheet open={!!name && (!!look || !!why)} onClose={onClose} title={tr("{name} for each row", { name: name ?? "" })} width={560}>
      <div className="sheet-body">
        {why && <p role="status">{said(why)}</p>}
        {look && (
          <>
            <div className="rows-map">
              <span className="faint">{tr("Box")}</span>
              <span className="faint">{tr("Column")}</span>
              {look.fields.map((f, i) => (
                <Fragment key={f}>
                  <span>
                    {f}
                    {look.map[i] !== null && <span className="faint">{tr("First row: {name}", { name: look.columns[look.map[i]].sample || "-" })}</span>}
                  </span>
                  <Select
                    label={tr("Column for {name}", { name: f })}
                    value={look.map[i] === null ? "" : String(look.map[i])}
                    options={[...(look.map[i] === null ? [{ value: "", label: tr("Choose a column") }] : []), ...look.columns.map((c, j) => ({ value: String(j), label: column(j), hint: c.sample }))]}
                    onChange={(v) => v && read({ text: look.text, head: look.head, map: look.map.map((c, j) => (j === i ? Number(v) : c)) })}
                  />
                </Fragment>
              ))}
            </div>
            {!!look.presses.length && <p>{tr("Pressed in every row: {name}", { name: look.presses.join(", ") })}</p>}
            <p>
              {over ? tr("{n} row was done on {date}. Do it again?|All {n} rows were done on {date}. Do them again?", { n: look.rows, date: dates.date(look.last!) }) : tr("{n} row|{n} rows", { n: look.rows })}
              {!!look.done && !over && <> · {tr("{n} was done before and is left out|{n} were done before and are left out", { n: look.done })}</>}
            </p>
            <span className="rc-sw">
              <span aria-hidden="true">{tr("The first line is names")}</span>
              <Switch label={tr("The first line is names")} on={look.head} onChange={(head) => read({ text: look.text, head, map: look.map })} />
            </span>
            {!!look.done && !over && (
              <span className="rc-sw">
                <span aria-hidden="true">{tr("Do those again too")}</span>
                <Switch label={tr("Do those again too")} on={again} onChange={setAgain} />
              </span>
            )}
            <p className="faint">{tr("A row that began is never done again by itself, also after a restart. It stops at the first row that does not work.")}</p>
          </>
        )}
        <input
          ref={file}
          type="file"
          accept=".csv,.tsv,.txt"
          hidden
          aria-label={tr("Choose a .csv file")}
          onChange={(e) => {
            const f = e.target.files?.[0];
            e.target.value = "";
            if (f) void fileText(f).then((text) => read({ text }));
          }}
        />
        <div className="sheet-actions">
          <Button onClick={() => read()}>{tr("Use what I copied")}</Button>
          <Button onClick={() => file.current?.click()}>{tr("Choose a .csv file")}</Button>
          <Button kind="primary" disabled={!ready} onClick={start}>
            {over ? tr("Do them again") : tr("Start")}
          </Button>
        </div>
      </div>
    </Sheet>
  );
}

/** Job f26: a routine's steps in plain words and its fields, to rename, remove, reorder and change. */
function RoutineSheet({ name, onClose, onSaved }: { name: string | null; onClose: () => void; onSaved: () => void }) {
  const toast = useToast();
  const [r, setR] = useState<RoutineOpen | null>(null);
  const [order, setOrder] = useState<number[]>([]); // the steps kept, as their first positions
  const [fields, setFields] = useState<(RoutineField | null)[]>([]);
  useEffect(() => {
    setR(null);
    if (!name) return;
    invoke("routine_open", { name }).then(
      (o) => {
        setR(o);
        setOrder(o.steps.map((_, i) => i));
        setFields(o.fields);
      },
      (e) => (toast(e.message, "error"), onClose()),
    );
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [name]);
  if (!r) return <Sheet open={false} onClose={onClose} title={tr("Routine")}>{null}</Sheet>;
  // A step shows its texts by field name; renaming shows at once.
  const line = (i: number) => r.fields.reduce((t, f, j) => t.split(`[${f.name}]`).join(`[${fields[j]?.name ?? f.name}]`), r.steps[i]);
  const used = (j: number) => order.some((i) => r.steps[i].includes(`[${r.fields[j].name}]`));
  const setField = (j: number, f: RoutineField) => setFields((all) => all.map((x, k) => (k === j ? f : x)));
  const move = (at: number, by: number) =>
    setOrder((o) => {
      const n = [...o];
      [n[at], n[at + by]] = [n[at + by], n[at]];
      return n;
    });
  const save = () =>
    invoke("routine_edit", { name: r.name, order, fields }).then(
      () => (toast(tr("Saved {name}.", { name: r.name }), "ok"), onSaved(), onClose()),
      (e) => toast(e.message, "error"),
    );
  return (
    <Sheet open onClose={onClose} title={r.name} width={560}>
      <div className="sheet-body">
        <ol className="steps" aria-label={tr("Steps")}>
          {order.map((i, at) => (
            <li key={i}>
              <span className="step-n">{num(at + 1)}</span>
              <span className="step-t">{said(line(i))}</span>
              <Button kind="ghost" size="sm" aria-label={tr("Move step {n} up", { n: at + 1 })} disabled={at === 0} onClick={() => move(at, -1)}>
                {tr("Up ~ move the step")}
              </Button>
              <Button kind="ghost" size="sm" aria-label={tr("Move step {n} down", { n: at + 1 })} disabled={at === order.length - 1} onClick={() => move(at, 1)}>
                {tr("Down ~ move the step")}
              </Button>
              <Button kind="ghost" size="sm" icon="trash" aria-label={tr("Remove step {n}", { n: at + 1 })} disabled={order.length === 1} onClick={() => setOrder((o) => o.filter((_, k) => k !== at))} />
            </li>
          ))}
        </ol>
        {fields.map((f, j) =>
          f && used(j) ? (
            <div key={j} className="rc-save">
              <Field label={tr("Name of field {n}", { n: j + 1 })} value={f.name} onChange={(v) => setField(j, { ...f, name: v })} />
              <span className="rc-sw">
                <span aria-hidden="true">{tr("Ask each time")}</span>
                <Switch label={tr("Ask for {name} each time", { name: f.name })} on={f.value === null} onChange={(ask) => setField(j, { ...f, value: ask ? null : "" })} />
              </span>
              {f.value !== null && <Field label={tr("Text for {name}", { name: f.name })} value={f.value} onChange={(v) => setField(j, { ...f, value: v })} />}
            </div>
          ) : null,
        )}
        <p className="faint">{tr("A field that is asked each time is typed only in the window and box where the routine put it. A field goes away with the last step that uses it.")}</p>
        <div className="sheet-actions">
          <Button kind="primary" onClick={save}>
            {tr("Save")}
          </Button>
        </div>
      </div>
    </Sheet>
  );
}



export function ReceiptSheet({ task, onClose }: { task: string | null; onClose: () => void }) {
  const toast = useToast();
  const [r, setR] = useState<Receipt | null>(null);
  const [failed, setFailed] = useState("");
  const [again, setAgain] = useState(0);
  const [name, setName] = useState("");
  const [taken, setTaken] = useState(""); // a name already in use: asked before it is replaced
  const save = async (replace: boolean) => {
    const n = name.trim();
    try {
      // Replace writes the new routine first and then swaps it in, so a failure keeps the old one (review 8b).
      await invoke("save_routine", { task: r!.task, name: n, replace });
      toast(tr("Saved {name}.", { name: n }), "ok");
      onClose();
    } catch (e) {
      const m = (e as Error).message;
      if (!replace && m.includes("already a routine")) setTaken(n);
      else toast(m, "error");
    }
  };
  useEffect(() => {
    if (!task) return;
    setName("");
    setR(null);
    setFailed("");
    let here = true; // an answer for a receipt that was closed meanwhile
    invoke("receipt", { task }).then((x) => here && setR(x), (e) => here && setFailed(e.message));
    return () => {
      here = false;
    };
  }, [task, again]);
  return (
    <Sheet open={!!task} onClose={onClose} title={tr("Receipt")} width={560}>
      {!r && <div className="sheet-body">{failed ? <Empty title={tr("Could not load the receipt")} text={said(failed)} action={<Button onClick={() => setAgain((n) => n + 1)}>{tr("Try again")}</Button>} /> : <Loading text={tr("Loading")} />}</div>}
      {r && (
        <div className="sheet-body">
          <h3 className="rc-t">{r.title}</h3>
          <div className="rc-meta">
            <EndPill of={r} />
            <span className="faint">
              {tr("{n} s", { n: num(r.ms / 1000, 1) })} · {usd(r.usd, 3)}
            </span>
          </div>
          {!!r.trace?.length && (
            <details>
              <summary>{tr("Timing")}</summary>
              <p className="faint mono" aria-label={tr("Timing")}>
                {r.trace.map(([stage, ms]) => `${said(stage[0].toUpperCase() + stage.slice(1))} ${tr("{n} s", { n: num(ms / 1000, 2) })}`).join(" · ")}
              </p>
            </details>
          )}
          {!!r.checks?.length && (
            <ul className="steps" aria-label={tr("What was asked")}>
              {r.checks.map((c, i) => (
                <li key={i}>
                  <span className="step-t">
                    {said(c.effect)}
                    <span className="faint"> · {said(c.seen)}</span>
                  </span>
                  <Pill tone={checkTone[c.status]}>{tr(checkWord[c.status])}</Pill>
                </li>
              ))}
            </ul>
          )}
          <ol className="steps">
            {r.steps.map((s, i) => (
              <motion.li key={i} initial={{ opacity: 0, x: -4 }} animate={{ opacity: 1, x: 0, transition: { delay: 0.04 * Math.min(i, 5) } }}>
                <span className="step-n">{num(i + 1)}</span>
                <span className="step-t">{said(s.text)}</span>
                <EndPill of={s} />
                <span className="faint mono">{tr("{n} s", { n: num(s.ms / 1000, 2) })}</span>
              </motion.li>
            ))}
          </ol>
          <div className="rc-save">
            <Field label={tr("Save as routine")} placeholder={tr("Name, for example Morning brief")} value={name} onChange={setName} />
            <Button disabled={!name.trim()} onClick={() => save(false)}>
              {tr("Save")}
            </Button>
          </div>
          {!!taken && taken === name.trim() && (
            <div className="rc-save">
              <p className="faint">{tr("There is already a routine called {name}. Replace it, or choose another name.", { name: taken })}</p>
              <Button kind="ghost" onClick={() => save(true)}>
                {tr("Replace it")}
              </Button>
            </div>
          )}
        </div>
      )}
    </Sheet>
  );
}
