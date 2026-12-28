import { Fragment, useEffect, useState, type ReactNode } from "react";
import { AnimatePresence, motion } from "motion/react";
import { invoke, type FoundAI, type ModelInfo, type Role } from "../../../shared/api";
import { useApp, useDates } from "../../../shared/store";
import { Icon } from "../../../shared/icons";
import { Button, Field, Pill, Select, Sheet, useToast } from "../../../shared/ui";
import type { Connector } from "../../../catalog/types";
import { Logo } from "../../Logo";
import { nameOf } from "../Home";
import mark from "../../../assets/logo-01.png";
import { ROLE_LABEL, afterUse, screenOnly, statusInfo, worked } from "./common";
import { type Hardware, docsUrl, hardware } from "./OnThisPC";
import { SetupParts, useSetup } from "./Setup";
import { said, t } from "../../../lang";

/** Honest notes for an agent used as the thinking AI. */
export const AGENT_NOTE: Record<string, string> = { // shown through t()
  "claude-code": "Uses your Claude sign-in. No key needed.",
  codex: "Uses your ChatGPT or Codex sign-in. No key needed.",
  opencode: "Uses the AI you set up in OpenCode.",
  "gemini-cli": "Uses your own Gemini sign-in. A key works better.",
  "kimi-code": "Uses your Kimi sign-in. No key needed. Kimi cannot turn off its own tools, so as the thinking AI it may still read files on this PC.",
};

/** The role value is this connection, or one of its models ("claude-code:haiku"). */
export const isConn = (role: string | null, id: string) => role === id || !!role?.startsWith(id + ":");

/** A role filled by one of a connection's models ("openai:gpt-4o"); an agent also offers its own default. */
export function BrainPick({ c, role = "brain", label = t("Use as thinking AI") }: { c: Connector; role?: Role; label?: string }) {
  const { app } = useApp();
  const toast = useToast();
  const cur = app.roles[role];
  const mine = isConn(cur, c.id);
  const [list, setList] = useState<ModelInfo[] | null>(null);
  const [pick, setPick] = useState(mine ? cur! : c.id);
  useEffect(() => {
    invoke("models", { provider: c.id }).then(
      (l) => {
        setList(l);
        // A model connection needs a model: the bare id is refused.
        setPick((p) => (l.some((m) => m.id === p) ? p : (l[0]?.id ?? p)));
      },
      () => setList([]),
    );
  }, [c.id]);
  const on = mine && pick === cur;
  if (list && !list.length && c.kind === "model") return <p className="faint small">{t("No models found yet. Test the connection, then open it again.")}</p>;
  const done = role === "brain" ? t("{name} is now the thinking AI.", { name: nameOf(pick) ?? "" }) : (afterUse(role, app.roles) ?? `${nameOf(pick)}: ${label}`);
  return (
    <div className="cs-roles" role="group" aria-label={role === "brain" ? c.name : `${c.name}, ${label}`}>
      {list && list.length > 1 && <Select label={role === "brain" ? t("{name} model", { name: c.name }) : role === "vision" ? t("{name} model for seeing", { name: c.name }) : t("{name} voice", { name: c.name })} value={pick} onChange={setPick} options={list.map((m) => ({ value: m.id, label: said(m.name) }))} width={170} />}
      <Button size="sm" kind={on ? "primary" : "secondary"} icon={on ? "check" : undefined} onClick={() => invoke("choose", { role, id: pick }).then(() => toast(done, "ok"), (e) => toast((e as Error).message, "error"))}>
        {label}
      </Button>
      {mine && <span className="faint small">{t("In use: {name}", { name: nameOf(cur) ?? "" })}</span>}
    </div>
  );
}

/** Small, fast models each provider lists, best first. Servers on this PC start with the first model they list. */
const PREFER: Record<string, string[]> = {
  anthropic: ["claude-haiku-4-5", "haiku"],
  openai: ["gpt-5-mini", "gpt-4.1-mini", "gpt-4o-mini"],
  gemini: ["gemini-2.5-flash", "gemini-flash-latest", "flash"],
  deepseek: ["deepseek-chat"],
  qwen: ["qwen-flash", "qwen-turbo", "qwen-plus"],
  glm: ["glm-4.5-air", "glm-4.5-flash"],
  kimi: ["kimi-k2-turbo-preview", "kimi-latest"],
  grok: ["grok-4-fast-non-reasoning", "grok-3-mini"],
  mistral: ["mistral-small-latest", "mistral-small"],
  groq: ["llama-3.1-8b-instant", "instant"],
  openrouter: ["google/gemini-2.5-flash", "openai/gpt-4.1-mini", "openai/gpt-4o-mini"],
};

/** The same families by name, so the newest version listed wins and no name above has to be kept up to date. Whole
 *  names only: "-lite", "-tts", "-image" and previews are other models. */
const NEWEST: Record<string, RegExp> = {
  anthropic: /^claude-haiku-[\d-]+$/,
  openai: /^gpt-[\d.]+-mini$/,
  gemini: /^(models\/)?gemini-[\d.]+-flash$/,
  glm: /^glm-[\d.]+-air$/,
  openrouter: /^google\/gemini-[\d.]+-flash$/,
};

/** The model to preselect: the newest of the provider's small family, else its preferred one, else the first listed. */
export function defaultModel(provider: string, names: string[]) {
  const newest = names.filter((n) => NEWEST[provider]?.test(n)).sort((a, b) => b.localeCompare(a, "en", { numeric: true }))[0];
  if (newest) return newest;
  for (const p of PREFER[provider] ?? []) {
    const hit = names.find((n) => n === p || n.endsWith("/" + p)) ?? names.find((n) => n.includes(p));
    if (hit) return hit;
  }
  return names[0] ?? "";
}

/** The model to choose by itself. When the server gives sizes (Ollama), the biggest that fits this PC, else the
 *  smallest; otherwise the provider's preferred one. A model for search (embedding) never thinks. */
export function bestModel(provider: string, list: ModelInfo[], hw: Pick<Hardware, "ram_mb" | "vram_mb"> | null) {
  const name = (m: ModelInfo) => m.id.slice(provider.length + 1);
  const chat = list.filter((m) => !/embed/i.test(m.id));
  const sized = chat.filter((m) => m.size).sort((a, b) => b.size! - a.size!);
  // Like speedHere: a model needs about its file size and a fifth more; 80% of memory is free for it.
  const room = ((hw?.ram_mb ?? 0) + (hw?.vram_mb ?? 0)) * 1024 * 1024 * 0.8;
  // The one we measured best for its size: suggested on any card it fits, before a larger one.
  const ours = chat.find((m) => name(m) === "qwen3.5:4b");
  if (ours && (hw?.vram_mb ?? 0) >= 3_500) return name(ours);
  if (sized.length && room) return name(sized.find((m) => m.size! * 1.2 <= room) ?? sized[sized.length - 1]);
  return defaultModel(provider, chat.map(name));
}

/** A model connection as a role: its models from the app, one preselected, any other picked or typed by hand.
 *  `auto` makes the preselected model the thinking AI when none is chosen yet, and says so. */
export function ModelPick({ c, roles, auto }: { c: Connector; roles: { role: Role; label: string }[]; auto?: boolean }) {
  const { app } = useApp();
  const toast = useToast();
  const name = (v: string) => v.slice(c.id.length + 1);
  const used = [...new Set(roles.map((r) => app.roles[r.role]).filter((v): v is string => !!v?.startsWith(c.id + ":")))];
  const [list, setList] = useState<{ value: string; label: string }[] | null>(null);
  const [pick, setPick] = useState("");
  const [typed, setTyped] = useState("");
  const model = typed.trim() || pick;
  const choose = (role: Role, m: string) => invoke("choose", { role, id: `${c.id}:${m}` });
  useEffect(() => {
    Promise.all([invoke("models", { provider: c.id }).catch(() => []), hardware().catch(() => null)]).then(([l, hw]) => {
      const opts = l.map((m) => ({ value: name(m.id), label: said(m.name) }));
      const m = used[0] ? name(used[0]) : bestModel(c.id, l, hw);
      setList(opts);
      if (opts.some((o) => o.value === m)) setPick(m);
      else setTyped(m);
      if (auto && m && !app.roles.brain)
        choose("brain", m).then(
          () => toast(l.length > 1 ? t("Chose {name} as the thinking AI, the best fit for this PC.", { name: m }) : t("Chose {name} as the thinking AI.", { name: m }), "ok"),
          (e) => toast((e as Error).message, "error"),
        );
    });
  }, [c.id]); // eslint-disable-line react-hooks/exhaustive-deps
  return (
    <div className="cs-model" role="group" aria-label={c.name}>
      {!!list?.length && <Select label={t("{name} model", { name: c.name })} value={pick} onChange={(v) => (setPick(v), setTyped(""))} options={list} width={260} />}
      <Field label={list?.length ? t("Or type a model name") : t("Model name")} help={list && !list.length ? t("This server did not list its models. Type the name it uses.") : undefined} value={typed} onChange={setTyped} />
      <div className="cs-roles">
        {roles.map((r) => {
          const on = app.roles[r.role] === `${c.id}:${model}`;
          return (
            <Button key={r.role} size="sm" kind={on ? "primary" : "secondary"} icon={on ? "check" : undefined} disabled={!model} onClick={() => choose(r.role, model).then(() => toast(afterUse(r.role, app.roles) ?? `${c.name} (${model}): ${r.label}`, "ok"), (e) => toast((e as Error).message, "error"))}>
              {r.label}
            </Button>
          );
        })}
      </div>
      {used.length > 0 && <span className="faint small">{t("In use: {name}", { name: used.map(name).join(", ") })}</span>}
    </div>
  );
}

/** `here`: the app found it on this PC and can set it up itself. */
export function ConnectorSheet({ c, onClose, here, look }: { c: Connector | null; onClose: () => void; here?: FoundAI; look: () => void }) {
  const { app } = useApp();
  const dt = useDates();
  const toast = useToast();
  const [keep, setKeep] = useState<Connector | null>(c);
  const [vals, setVals] = useState<Record<string, string>>({});
  const [busy, setBusy] = useState<"connect" | "test" | null>(null);
  const [msg, setMsg] = useState<{ ok: boolean; text: string } | null>(null);
  useEffect(() => {
    if (c) {
      setKeep(c);
      setVals({});
      setMsg(null);
    }
  }, [c]);
  const x = c ?? keep;
  const setup = useSetup(x?.id ?? "", look);
  if (!x) return null;
  const st = app.connections[x.id];
  const missing = x.fields.filter((f) => !f.optional && !vals[f.key]?.trim());
  const onScreen = screenOnly(x);
  const no = !!x.unsupported;
  const roles = x.roles ?? [];
  // A model connection's roles, thinking and a Windows voice are picked from a list; the rest take the bare id.
  const picked = (r: Role) => x.kind === "model" || r === "brain" || x.id === "windows-voices";
  // Never worked: nothing to reconnect or disconnect yet, only another try.
  const fresh = !!st && !/ready|testing|installed/.test(st.status) && !worked(app.connections).includes(x.id);

  // An address typed by hand goes the plain way.
  const own = !!here && st?.status !== "ready" && !Object.values(vals).some((v) => v.trim());
  const testing = busy || setup.busy;

  const run = async (what: "connect" | "test") => {
    setBusy(what);
    try {
      const r = what === "connect" ? await invoke("connect", { id: x.id, fields: vals }) : await invoke("test", { id: x.id });
      setMsg({ ok: r.ok, text: r.message });
      if (r.ok && what === "connect") setVals({});
    } catch (e) {
      setMsg({ ok: false, text: (e as Error).message });
    }
    setBusy(null);
  };

  return (
    <Sheet open={!!c} onClose={onClose} title={t(x.name)} labelHidden width={580}>
      <div className="sheet-body">
        <Join logo={<Logo logo={x.logo} name={x.name} size={52} />} state={testing ? "busy" : own && setup.end && !setup.end.ok ? "bad" : msg ? (msg.ok ? "ok" : "bad") : st?.status === "ready" ? "ok" : /offline|reconnect/.test(st?.status ?? "") ? "bad" : "rest"} />
        <AnimatePresence>
          {(busy || (msg && !setup.busy)) && (
            <motion.p role="status" className={`cs-msg join-msg ${busy ? "" : msg!.ok ? "ok" : "bad"}`} initial={{ opacity: 0, height: 0 }} animate={{ opacity: 1, height: "auto" }} exit={{ opacity: 0, height: 0 }}>
              {busy ? t("Testing the connection") : said(msg!.text)}
            </motion.p>
          )}
        </AnimatePresence>
        <div className="cs-head">
          <div>
            <h3 className="cs-name">{t(x.name)}</h3>
            <div className="cs-sub">
              {no ? <Pill>{t("Not supported yet")}</Pill> : st && !fresh ? <Pill tone={statusInfo[st.status].tone}>{t(statusInfo[st.status].label)}</Pill> : <Pill>{onScreen ? t("Works on screen") : t("Not connected")}</Pill>}
              <span className="faint">{x.local ? t("Runs on this PC") : t("Runs online")}</span>
              {st?.tested && <span className="faint">{t("Tested {time}", { time: dt.time(st.tested) })}</span>}
            </div>
          </div>
        </div>
        <p className="muted">{t(x.summary)}</p>
        {no && <p role="status" className="cs-msg">{t(x.unsupported ?? "")}</p>}

        {!no && (
          <>
            <h4 className="h2">{t("What it can do")}</h4>
            <ul className="abil">
              {x.abilities.map((a) => (
                <li key={a}>
                  <Icon name="check" size={14} /> {t(a)}
                </li>
              ))}
            </ul>
          </>
        )}

        {own && <SetupParts key={x.id} f={here!} setup={setup} look={look} />}
        {!no && x.fields.length > 0 && !st?.status?.match(/ready|testing|installed/) && (
          <div className="cs-fields">
            {/* Optional settings that are not keys (server address, read-only tools, command) wait under More options. */}
            {x.fields.map((f, i) => !(f.optional && !f.secret) && (
              <Fragment key={f.key}>
                <Field label={t(f.label)} secret={f.secret} help={t(f.help)} optional={f.optional} value={vals[f.key] ?? ""} onChange={(v) => setVals((s) => ({ ...s, [f.key]: v }))} onEnter={() => !missing.length && run("connect")} autoFocus={i === 0 && !msg && !busy} />
                {f.link && (
                  <a className="small" href={f.link} target="_blank" rel="noreferrer">
                    <Icon name="external" size={13} /> {t("Make a key")}
                  </a>
                )}
              </Fragment>
            ))}
            {x.fields.some((f) => f.optional && !f.secret) && (
              <details className="cs-more">
                <summary>{t("More options")}</summary>
                {x.fields.map((f, i) => f.optional && !f.secret && (
              <Fragment key={f.key}>
                <Field label={t(f.label)} secret={f.secret} help={t(f.help)} optional={f.optional} value={vals[f.key] ?? ""} onChange={(v) => setVals((s) => ({ ...s, [f.key]: v }))} onEnter={() => !missing.length && run("connect")} autoFocus={i === 0 && !msg && !busy} />
                {f.link && (
                  <a className="small" href={f.link} target="_blank" rel="noreferrer">
                    <Icon name="external" size={13} /> {t("Make a key")}
                  </a>
                )}
              </Fragment>
                ))}
              </details>
            )}
          </div>
        )}
        {!no && /ready|testing|installed/.test(st?.status ?? "") && <ReadOnlyTools key={x.id} x={x} />}
        {onScreen && <p className="muted small">{t("There is nothing to connect. It sees the app on your screen and uses it for you.")}</p>}

        {!msg && !testing && !setup.end && st?.message && /reconnect|offline|limited/.test(st.status) && <p role="status" className="cs-msg bad">{said(st.message)}</p>}

        {/ready|installed/.test(st?.status ?? "") && roles.length > 0 && (
          <>
            {x.kind === "agent" && <p className="muted small">{t(AGENT_NOTE[x.id] ?? "")}</p>}
            {own ? null : x.kind === "model" ? (
              <ModelPick key={x.id} c={x} roles={roles.map((r) => ({ role: r, label: t(ROLE_LABEL[r]) }))} auto={roles.includes("brain") && !x.local} />
            ) : (
              roles.filter(picked).map((r) => <BrainPick key={x.id + r} c={x} role={r} label={t(ROLE_LABEL[r])} />)
            )}
            {roles.some((r) => !picked(r)) && (
              <div className="cs-roles">
                {roles
                  .filter((r) => !picked(r))
                  .map((r) => {
                    const on = app.roles[r] === x.id;
                    return (
                      <Button key={r} size="sm" kind={on ? "primary" : "secondary"} icon={on ? "check" : undefined} onClick={() => invoke("choose", { role: r, id: x.id }).then(() => toast(afterUse(r, app.roles) ?? `${x.name}: ${t(ROLE_LABEL[r])}`, "ok"), (e) => toast((e as Error).message, "error"))}>
                        {t(ROLE_LABEL[r])}
                      </Button>
                    );
                  })}
              </div>
            )}
          </>
        )}

        {x.id.endsWith("-live") && /ready/.test(st?.status ?? "") && (
          <div className="cs-roles">
            <Button size="sm" kind={app.settings.voice.live === x.id ? "primary" : "secondary"} icon={app.settings.voice.live === x.id ? "check" : undefined} onClick={() => { const on = app.settings.voice.live === x.id; invoke("set", { path: "voice.live", value: on ? "" : x.id }).then(() => toast(on ? t("Live voice is off. The voice on this PC is back.") : t("{name} is on. Tap the talk key to start a call.", { name: x.name }), "ok"), (e) => toast((e as Error).message, "error")); }}>
              {app.settings.voice.live === x.id ? t("Used for live voice") : t("Use for live voice")}
            </Button>
          </div>
        )}

        <div className="sheet-actions">
          {docsUrl(x.docs) && (
            <a className="btn btn-ghost btn-sm" href={docsUrl(x.docs)} target="_blank" rel="noreferrer">
              <Icon name="external" size={15} /> {t("Docs")}
            </a>
          )}
          <span className="grow" />
          {st && (
            <Button kind="danger" size="md" onClick={() => invoke("disconnect", { id: x.id }).then(() => (setMsg(null), toast(fresh ? t("Removed what you entered for {name}.", { name: x.name }) : t("Disconnected {name}.", { name: x.name }))))}>
              {/* A failed first try may have stored a key: it must still be removable. */}
              {fresh ? t("Remove") : t("Disconnect")}
            </Button>
          )}
          {st && !fresh && !no && (
            <Button busy={busy === "test"} onClick={() => run("test")}>
              {t("Test")}
            </Button>
          )}
          {(!st || st.status !== "ready") && !onScreen && !no && !own && (
            <Button kind="primary" busy={busy === "connect"} disabled={missing.length > 0} onClick={() => run("connect")}>
              {fresh ? t("Try again") : st ? t("Reconnect") : t("Connect")}
            </Button>
          )}
        </div>
      </div>
    </Sheet>
  );
}

/** A connected tool server's read-only list, changed without retyping the rest. */
function ReadOnlyTools({ x }: { x: Connector }) {
  const toast = useToast();
  const f = x.fields.find((f) => f.key === "read_only");
  const [v, setV] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    if (f) invoke("fields", { id: x.id }).then((s) => setV(s.read_only ?? ""), () => setV(""));
  }, [x.id, f]);
  if (!f || v === null) return null;
  const save = () => {
    setBusy(true);
    invoke("connect", { id: x.id, fields: { read_only: v } })
      .then((r) => toast(r.ok ? t("Saved the read-only tools.") : r.message, r.ok ? "ok" : "error"), (e) => toast((e as Error).message, "error"))
      .finally(() => setBusy(false));
  };
  return (
    <div className="cs-fields">
      <Field label={t(f.label)} help={t(f.help)} optional value={v} onChange={setV} onEnter={save} />
      <Button size="sm" busy={busy} onClick={save}>
        {t("Save")}
      </Button>
    </div>
  );
}

type Way = "rest" | "busy" | "ok" | "bad";
const ARC = "M-62 9Q0 -25 62 9";
/** Our mark, the other one, and the way between them over the sky, the same to the left and right of its middle. Testing:
 *  a light goes to and fro. Connected: the whole way is lit, with a tick. Not connected: a cloud lies on it. */
function Join({ logo, state }: { logo: ReactNode; state: Way }) {
  return (
    <div className={`join ${state}`} data-state={state} aria-hidden="true">
      <img src={mark} alt="" width={58} height={58} />
      <svg width="140" height="52" viewBox="-70 -26 140 52" fill="none" strokeLinecap="round" strokeLinejoin="round">
        <path className="join-way" d={ARC} pathLength={1} />
        {state === "busy" && <path className="join-light" d={ARC} pathLength={1} />}
        {state === "ok" && <motion.path className="join-lit" d={ARC} initial={{ pathLength: 0 }} animate={{ pathLength: 1 }} transition={{ duration: 0.5, ease: [0.3, 0, 0.2, 1] }} />}
        {state === "ok" && <motion.path className="join-tick" d="m-5.5 -8 4 4L5.5 -12" initial={{ pathLength: 0, opacity: 0 }} animate={{ pathLength: 1, opacity: 1 }} transition={{ delay: 0.35, duration: 0.25 }} />}
        {state === "bad" && <motion.path className="join-cloud" d="M-9 0a5.5 5.5 0 0 1-.6-10.9A9 9 0 0 1 7-13.6 6.9 6.9 0 0 1 9 0z" initial={{ opacity: 0, y: -5 }} animate={{ opacity: 1, y: 0 }} transition={{ duration: 0.3 }} />}
      </svg>
      {logo}
    </div>
  );
}
