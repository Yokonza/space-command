// Setting up an AI that is on this PC: what was found, one "Set up", a model to choose, live steps, then Running.
import { useCallback, useEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import { invoke, listen, type FoundAI, type SetupEnd, type SetupStep } from "../../../shared/api";
import { useApp } from "../../../shared/store";
import { Button, Pill, Progress, Select, useAsk, useToast } from "../../../shared/ui";
import { connectors } from "../../catalog";
import { Logo } from "../../Logo";
import { MarkIcon } from "../../Timeline";
import { nameOf } from "../Home";
import { AGENT_NOTE, isConn } from "./Services";
import { said, t as tr } from "../../../lang";

/** Who makes it; the app can install these the official way. */
const MAKER: Record<string, string> = { "claude-code": "Anthropic", codex: "OpenAI", "gemini-cli": "Google", opencode: "OpenCode" };
/** Offered also when they are missing: most people have one of these plans. */
const OFFER = ["claude-code", "codex"];
const LINE: Record<string, string> = { // shown through t()
  "claude-code": "Your Claude plan, through Claude Code. No key needed.",
  codex: "Your ChatGPT plan, through Codex. No key needed.",
};

/** The AIs on this PC. Null while it looks; "failed" when it could not. Looks again when the window comes back. */
export function useFound() {
  const [found, setFound] = useState<FoundAI[] | null | "failed">(null);
  const look = useCallback(() => invoke("ai_found").then(setFound, () => setFound((was) => (Array.isArray(was) ? was : "failed"))), []);
  useEffect(() => {
    look();
    addEventListener("focus", look);
    return () => removeEventListener("focus", look);
  }, [look]);
  return [found, look] as const;
}

let latest = 0; // the app ends a running setup when a new one begins, in any row: the old one then says nothing

/** One setup: the steps the app reports as they happen, and how it ended. */
export function useSetup(id: string, after: () => void) {
  const [steps, setSteps] = useState<SetupStep[]>([]);
  const [end, setEnd] = useState<SetupEnd | null>(null);
  const [busy, setBusy] = useState(false);
  const turn = useRef(0);
  useEffect(() => {
    turn.current = -1; // another AI in the same sheet: what comes late is not its own
    setSteps([]), setEnd(null), setBusy(false);
    // A step said again in other words (a server that takes long to start) is still one step.
    return listen("ai-setup", (e) => e.id === id && setSteps((l) => [...(l.at(-1)?.step === e.step ? l.slice(0, -1) : l), e]));
  }, [id]);
  const run = async (model?: string) => {
    const mine = (turn.current = ++latest);
    setBusy(true), setEnd(null), setSteps([]);
    const r = await invoke("ai_setup", { id, role: "brain", ...(model ? { model } : {}) }).catch((e): SetupEnd => ({ ok: false, state: "stopped", say: (e as Error).message, can: "" }));
    if (mine !== turn.current) return;
    setBusy(false);
    if (mine !== latest) return;
    setEnd(r);
    after();
  };
  return { steps, end, busy, run };
}

/** It thinks for the person. A model file runs in Space Command itself: "this-pc" in the role. */
const thinks = (f: FoundAI, brain: string | null) => isConn(brain, f.id) || (f.id === "llama-cpp" && isConn(brain, "this-pc"));
const isRunning = (f: FoundAI, brain: string | null) => thinks(f, brain) && f.state === "running";
const why = (say: string) => said(say.replace(/^Setup could not be completed\.\s*/, "")); // the app says it first, here it is the heading

/** The model, the button, the steps and the end; in a row of the list and in the AI's own sheet. */
export function SetupParts({ f, setup, look }: { f: FoundAI; setup: ReturnType<typeof useSetup>; look: () => void }) {
  const { app } = useApp();
  const toast = useToast();
  const [asking, ask] = useAsk();
  const [picked, setPicked] = useState<string>();
  const [fetching, setFetching] = useState(false);
  const { steps, end, busy, run } = setup;
  // Model ids are the app's own: they go back as they came. "" leaves the choice to the app, and says which it is.
  const quick = f.models.find((m) => m.id === f.quick)?.name;
  const own = f.kind === "local" ? tr("Best for this PC") : quick && tr("Quick ({model})", { model: quick[0].toUpperCase() + quick.slice(1) });
  const list = own && !f.model ? [{ id: "", name: own }, ...f.models] : f.models;
  const pick = list.find((m) => m.id === picked);
  const model = (pick ?? list.find((m) => m.id === f.model) ?? list[0])?.id ?? "";
  const running = isRunning(f, app.roles.brain) && (!picked || picked === f.model);
  const failed = end && !end.ok;
  const go = () => run(pick || f.model ? model || undefined : undefined); // no model before the person chose one, now or earlier
  // The one thing that helps after a failure, as the app names it.
  const [can, what] = [end?.can?.split(":")[0], end?.can?.slice(end.can.indexOf(":") + 1) ?? ""];
  const dl = can === "download" ? app.downloads[what] : undefined, got = useRef(false);
  useEffect(() => {
    if (dl && dl.status !== "ready") got.current = true;
    else if (dl && got.current) (got.current = false), go(); // the model has arrived: the setup goes on by itself
  }, [dl?.status]); // eslint-disable-line react-hooks/exhaustive-deps
  const getting = dl && dl.status !== "failed" && dl.status !== "ready";
  const help = (e: Promise<unknown>) => void e.catch((e) => toast((e as Error).message, "error"));
  const install = async () => {
    if (!(await ask(tr("Install {tool}?", { tool: f.name }), tr("From {maker}, the official way. It takes about a minute, then it may ask you to sign in.", { maker: MAKER[f.id] ?? f.name }), tr("Install")))) return;
    setFetching(true);
    const ok = await invoke("install_agent", { id: f.id }).then(() => true, (e) => (toast((e as Error).message, "error"), false));
    setFetching(false);
    look();
    if (ok) go();
  };
  const missing = !f.installed && OFFER.includes(f.id);
  return (
    <div className="su">
      {asking}
      <div className="su-act">
        {list.length > 1 && <Select label={tr("{name} model", { name: f.name })} value={model} onChange={setPicked} options={list.map((m) => ({ value: m.id, label: said(m.name) }))} width={220} />}
        {/* a failed setup has its one button beside the reason */}
        {missing && !failed && (
          <Button size="sm" busy={fetching} aria-label={`${tr("Install")}: ${f.name}`} onClick={install}>
            {tr("Install")}
          </Button>
        )}
        {!missing && !running && !failed && (
          <Button size="sm" kind="primary" busy={busy} aria-label={`${tr("Set up")}: ${f.name}`} onClick={go}>
            {tr("Set up")}
          </Button>
        )}
      </div>
      <AnimatePresence initial={false}>
        {(busy || failed) && (
          <motion.div key="live" className="su-live" initial={{ opacity: 0, height: 0 }} animate={{ opacity: 1, height: "auto" }} exit={{ opacity: 0, height: 0 }}>
            {busy && (
              <ol className="tl" role="status" aria-label={tr("Steps")}>
                {(steps.length ? steps : [{ id: f.id, step: "find" as const, say: tr("Starting") }]).map((s, i, all) => {
                  const on = i === all.length - 1 && s.step !== "done";
                  return (
                    <motion.li key={s.step} className={`tl-i ${on ? "run" : "ok"}`} initial={{ opacity: 0, x: -8 }} animate={{ opacity: 1, x: 0 }}>
                      <MarkIcon m={on ? "run" : "ok"} />
                      <span>{said(s.say)}</span>
                    </motion.li>
                  );
                })}
              </ol>
            )}
            {failed && (
              <div className={`su-fail${getting ? " get" : ""}`} role="alert">
                <div className="grow">
                  <strong>{getting ? tr("Downloading {name}", { name: nameOf(what) ?? what }) : tr("Setup could not be completed")}</strong>
                  {getting ? <Progress value={dl.total && dl.status === "downloading" ? dl.done / dl.total : null} label={tr("Downloading {name}", { name: nameOf(what) ?? what })} /> : <p>{why(end.say)}</p>}
                </div>
                {can === "install" ? (
                  <Button size="sm" busy={fetching} onClick={install}>
                    {tr("Install")}
                  </Button>
                ) : can === "download" ? (
                  !getting && (
                    <Button size="sm" icon="download" onClick={() => help(invoke("download", { id: what }))}>
                      {dl?.status === "failed" ? tr("Try again") : tr("Download")}
                    </Button>
                  )
                ) : can === "open" ? (
                  <Button size="sm" icon="external" onClick={() => help(invoke("open_docs", { url: what }))}>
                    {tr("Get {name}", { name: f.name })}
                  </Button>
                ) : (
                  // a sign-in window is open by now: the setup goes on from there
                  <Button size="sm" onClick={go}>
                    {tr("Try again")}
                  </Button>
                )}
              </div>
            )}
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}

/** The first thing on the page: every AI already here, those that run first. No key where a plan or a server does. */
export function OnYourPC({ found, look }: { found: ReturnType<typeof useFound>[0]; look: () => void }) {
  const { app } = useApp();
  const list = Array.isArray(found) ? found.filter((f) => (f.installed && f.state !== "missing") || OFFER.includes(f.id)) : [];
  const rank = (f: FoundAI) => (thinks(f, app.roles.brain) ? 0 : f.installed ? 1 : 2);
  if (Array.isArray(found) && !list.length) return null;
  const head = list.length && !list.some((f) => f.installed) ? tr("Choose an AI") : tr("Found on this PC"); // only offers: nothing was found
  return (
    <section className="store accounts" aria-label={head}>
      <h2 className="h2">{head}</h2>
      {!found && <p className="su-look faint">{tr("Looking for AIs on this PC.")}</p>}
      {found === "failed" && (
        <div className="srow">
          <span className="grow">{tr("Could not look for AIs on this PC.")}</span>
          <Button size="sm" onClick={look}>
            {tr("Try again")}
          </Button>
        </div>
      )}
      {[...list].sort((a, b) => rank(a) - rank(b)).map((f) => (
        <Row key={f.id} f={f} look={look} />
      ))}
    </section>
  );
}

function Row({ f, look }: { f: FoundAI; look: () => void }) {
  const { app } = useApp();
  const setup = useSetup(f.id, look);
  const c = connectors.find((x) => x.id === f.id);
  const running = isRunning(f, app.roles.brain);
  return (
    <div className="srow su-row" role="group" aria-label={f.name}>
      <Logo logo={c?.logo ?? ""} name={f.name} size={44} />
      <div className="srow-main">
        <div className="srow-t">
          {f.name} <Pill tone={running ? "ok" : "plain"}>{running ? tr("Running ~ this AI is on") : f.installed ? tr("Installed") : tr("Not on this PC")}</Pill>
        </div>
        <div className="srow-m faint">{tr(LINE[f.id] ?? AGENT_NOTE[f.id] ?? c?.summary ?? "")}</div>
      </div>
      <SetupParts f={f} setup={setup} look={look} />
    </div>
  );
}
