import { useEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import { invoke, listen } from "../../../shared/api";
import { useApp } from "../../../shared/store";
import { Icon, hoverable, type IconName } from "../../../shared/icons";
import { Button, Field, Pill, Progress, Select, useToast } from "../../../shared/ui";
import { connectors, downloads } from "../../catalog";
import { AGENT_NOTE, BrainPick, FailNote, ModelPick, chooseAs, isConn, statusInfo } from "../Connections";
import { Logo } from "../../Logo";
import { isLight } from "./Voice";
import { AddOwnModel } from "../connections/LocalModels";
import { OnYourPC, useFound } from "../connections/Setup";
import { said, size, t } from "../../../lang";

/** "Best for this PC": one Qwen 3.5 that Space Command runs itself (no other app), by the graphics card's memory.
 *  Without a card the processor does the work, so the smallest answers soonest; light mode also takes the smallest. */
export function localBrain(ramMb: number, light = isLight(undefined, ramMb), vramMb = 0) {
  const pick = (b: string) => downloads.find((d) => d.id === `qwen3.5-${b}`)!;
  if (light || vramMb < 3_500) return pick("2b");
  return pick("4b"); // 9b was no more often right and slower, also on a 12 GB card (docs/archive/REPORT-r39m.md)
}

/** A light PC whose graphics card cannot carry even the small AI: it is told so, and what to use instead (r39o). */
export const tooHeavy = (light: boolean, vramMb = 0) => light && vramMb < 3_500;

export function ChooseAI({ local, light, heavy = false, onWay }: { local: ReturnType<typeof localBrain>; light: boolean; heavy?: boolean; onWay?: (way: string) => void }) {
  const { app } = useApp();
  const toast = useToast();
  // Coding agents the app found on this PC (Claude Code, Codex, ...): no key needed.
  // Those in the list above are set up there.
  const [found, look] = useFound(), above = Array.isArray(found) ? found : [];
  const agents = connectors.filter((c) => c.kind === "agent" && app.connections[c.id] && !above.some((f) => f.id === c.id));
  const localAs = local && chooseAs(local)[1];
  const [way, setWay] = useState<"local" | "cloud" | "agent" | "later" | "">(agents.some((c) => isConn(app.roles.brain, c.id)) ? "agent" : app.roles.brain && app.roles.brain !== localAs ? "cloud" : "local");
  const dl = local && app.downloads[local.id];
  // Something here can be set up: no download is suggested over it, another way opens when it is pressed.
  const here = above.some((f) => f.installed), chose = useRef(!!dl);
  useEffect(() => { if (here && !chose.current) setWay((w) => (w === "local" ? "" : w)); }, [here]);
  useEffect(() => onWay?.(way), [way]); // eslint-disable-line react-hooks/exhaustive-deps
  const [prov, setProv] = useState("");
  const [vals, setVals] = useState<Record<string, string>>({});
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<{ ok: boolean; text: string } | null>(null);
  const request = useRef(0);
  // Null until Ollama reports the size: the bar runs without a number.
  const [pct, setPct] = useState<number | null>(null);
  useEffect(() => listen("download", (d) => d.id === local?.id && setPct(d.total ? d.done / d.total : null)), [local?.id]);
  const models = connectors.filter((c) => c.kind === "model" && !c.local);
  const pc = models.find((m) => m.id === prov);
  // A local AI is slow on a small PC: suggest a coding agent already signed in here instead.
  useEffect(() => {
    if (light && agents.length && !app.roles.brain) setWay("agent");
  }, [light, agents.length]); // eslint-disable-line react-hooks/exhaustive-deps

  const ways = [
    { v: "local" as const, t: t("On this PC"), d: light ? t("Private and free. Needs a download. Slow on this PC.") : t("Private and free. Needs a download."), icon: "chip" as IconName },
    { v: "cloud" as const, t: t("Online, with a key"), d: t("Fast and strong. Your words go to them; they charge per use."), icon: "globe" as IconName },
    ...(agents.length ? [{ v: "agent" as const, t: t("Coding agent on this PC"), d: t("Use {name} with your own sign-in.", { name: agents.map((a) => a.name).join(", ") }), icon: "agents" as IconName }] : []),
    { v: "later" as const, t: t("Decide later"), d: t("Simple orders work without an AI."), icon: "waiting" as IconName },
  ];
  return (
    <div className="fr-wide">
      <h1 className="fr-h">{t("Choose how it thinks")}</h1>
      <p className="sub">{t("You can change this any time in Connections.")}</p>
      <OnYourPC found={found} look={look} />
      <p className="fr-q">{t("Or another way")}</p>
      <div className={`fr-opts ${ways.length > 3 ? "four" : "three"}`} role="radiogroup" aria-label={t("Where the AI runs")}>
        {ways.map((o) => (
          <motion.button key={o.v} role="radio" aria-checked={way === o.v} className={`fr-opt ${way === o.v ? "on" : ""}`} onClick={() => ((chose.current = true), setWay(o.v))} {...hoverable} whileTap={{ scale: 0.98 }}>
            <Icon name={o.icon} size={20} />
            <strong>{o.t}</strong>
            <span className="faint">{o.d}</span>
          </motion.button>
        ))}
      </div>
      <AnimatePresence mode="wait" initial={false}>
        <motion.div key={way} className="fr-panel" initial={{ opacity: 0, y: 6 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0 }}>
          {way === "local" && heavy && (
            <p className="sub" role="note">
              {t("A local AI is too heavy for this PC: an answer can take minutes. Orders like “open YouTube” work without any AI. For the rest, use an account of yours above, or an AI online.")}
            </p>
          )}
          {way === "local" && local && (
            <div className="fr-model">
              <Logo logo={local.logo} name={local.name} size={44} />
              <div className="grow">
                <strong>{local.name}</strong> {!heavy && <Pill>{t("Best for this PC")}</Pill>}
                <div className="faint small">
                  {t("{size} download · needs {memory} memory", { size: size(local.size_mb), memory: size(local.ram_mb) })}
                </div>
                {dl?.status === "failed" && (
                  <div className="cs-roles">
                    <FailNote dl={dl} id={local.id} />
                  </div>
                )}
                {dl && dl.status !== "ready" && dl.status !== "failed" && <Progress value={dl.status === "installing" ? null : pct} label={t("Downloading {name}", { name: local.name })} />}
              </div>
              {!dl || dl.status === "failed" ? (
                <Button icon="download" onClick={() => invoke("download", { id: local.id }).catch((e) => toast(e.message, "error"))}>
                  {dl ? t("Retry") : t("Download")}
                </Button>
              ) : dl.status === "ready" ? (
                app.roles.brain === localAs ? (
                  <span className="fit ok">{t("Ready to use")}</span>
                ) : (
                  <Button onClick={() => invoke("choose", { role: "brain", id: local.id })}>
                    {t("Use it")}
                  </Button>
                )
              ) : dl.status === "installing" ? (
                <span className="faint small">{t("Checking and installing")}</span>
              ) : (
                <Button kind="ghost" onClick={() => invoke("cancel_download", { id: local.id })}>
                  {t("Cancel")}
                </Button>
              )}
            </div>
          )}
          {way === "local" && <AddOwnModel kind="model" />}
          {way === "cloud" && (
            <div className="fr-cloud">
              <Select
                label={t("Provider")}
                value={prov}
                onChange={(v) => {
                  request.current++;
                  setProv(v);
                  setVals({});
                  setResult(null);
                  setBusy(false);
                }}
                options={[{ value: "", label: t("Choose a provider") }, ...models.map((m) => ({ value: m.id, label: m.name }))]}
                width={240}
              />
              {pc?.fields.map((f) => (
                <Field key={f.key} label={t(f.label)} secret={f.secret} help={t(f.help)} optional={f.optional} value={vals[f.key] ?? ""} onChange={(v) => setVals((s) => ({ ...s, [f.key]: v }))} />
              ))}
              {pc && (
                <div>
                  <Button
                    kind="primary"
                    busy={busy}
                    disabled={pc.fields.some((f) => !f.optional && !vals[f.key]?.trim())}
                    onClick={async () => {
                      const id = ++request.current;
                      setBusy(true);
                      const r = await invoke("connect", { id: pc.id, fields: vals }).catch((e) => ({ ok: false, message: (e as Error).message }));
                      if (id !== request.current) return;
                      setBusy(false);
                      setResult({ ok: r.ok, text: r.message });
                    }}
                  >
                    {t("Connect and test")}
                  </Button>
                </div>
              )}
              {result && (
                <p role="status" className={`cs-msg ${result.ok ? "ok" : "bad"}`}>
                  {said(result.text)}
                </p>
              )}
              {pc && app.connections[pc.id]?.status === "ready" && <ModelPick key={pc.id} c={pc} roles={[{ role: "brain", label: t("Think with it") }]} auto />}
            </div>
          )}
          {way === "agent" && (
            <div className="fr-agents" role="group" aria-label={t("Coding agents on this PC")}>
              {agents.map((a) => (
                <div key={a.id} className="fr-model">
                  <Logo logo={a.logo} name={a.name} size={40} />
                  <div className="grow">
                    <strong>{a.name}</strong> <Pill tone={statusInfo[app.connections[a.id].status].tone}>{t(statusInfo[app.connections[a.id].status].label)}</Pill>
                    <div className="faint small">{t(AGENT_NOTE[a.id] ?? "")}</div>
                    <BrainPick c={a} />
                  </div>
                </div>
              ))}
            </div>
          )}
          {way === "later" && <p className="muted">{t("Orders like “open YouTube” work now. For the rest, choose an AI in Connections when you like.")}</p>}
        </motion.div>
      </AnimatePresence>
    </div>
  );
}
