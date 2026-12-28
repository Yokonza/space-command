import { useEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import { invoke, listen, type Commands, type Download, type Role } from "../../../shared/api";
import { useApp, useSpring } from "../../../shared/store";
import { Icon, hoverable } from "../../../shared/icons";
import { Button, Pill, Progress, Sheet, useLater, useToast } from "../../../shared/ui";
import type { Downloadable } from "../../../catalog/types";
import { Logo } from "../../Logo";
import { Browse } from "../../../shared/parts/fields";
import { afterUse, mb } from "./common";
import { language, pct, said, t as tr } from "../../../lang";

export type Hardware = Commands["hardware"][1];
let hardwareOnce: Promise<Hardware> | undefined;
/** This PC's memory and graphics card from the app, asked once and shared. */
export const hardware = () =>
  (hardwareOnce ??= invoke("hardware").catch((e) => {
    hardwareOnce = undefined;
    throw e;
  }));
/** `hardware()` for a component: null until it answers. */
export function useHardware() {
  const [hw, setHw] = useState<Hardware | null>(null);
  useEffect(() => {
    hardware().then(setHw, () => undefined);
  }, []);
  return hw;
}

/* Rough speed on this PC from the app's hardware report. Real numbers come after first use. No fit is claimed while unknown. */
export function speedHere(d: Downloadable, hw: Pick<Hardware, "ram_mb" | "vram_mb"> | null) {
  const ram = hw?.ram_mb ?? 0;
  // Ollama splits a model between graphics memory and RAM, so both count for it.
  const mem = ram + (d.ollama ? hw?.vram_mb ?? 0 : 0);
  const fits = // shown through t()
    !ram ? null : d.ram_mb <= mem * 0.8 ? "Fits this PC" : d.ram_mb <= mem ? "Tight on memory" : "Needs more memory";
  const gb = d.size_mb / 1024;
  const cpu = Math.max(1, Math.round((40 / gb) * 0.75));
  const speed =
    d.role === "hear" || d.role === "speak"
      ? gb < 0.8 ? tr("Faster than real time") : tr("About real time on the processor")
      : hw && d.ram_mb > hw.vram_mb ? tr("About {n} word a second on the processor|About {n} words a second on the processor", { n: cpu }) : tr("About {n} words a second with a graphics card, {slow} without", { n: Math.round((280 / gb) * 0.75), slow: cpu });
  return { fits, speed };
}

/* Store: download models and voices like extensions. */

/** Plain words for a failed download. */
export const failWords = (d: Download) => (d.message === "Canceled." ? tr("Download canceled.") : d.message ? tr("Download failed: {why}", { why: said(d.message) }) : tr("Download failed."));

/** A failed download in words and, when Ollama is missing or stopped, a way to get it. */
export function FailNote({ dl, id }: { dl: Download; id?: string }) {
  const toast = useToast();
  const tell = (p: Promise<unknown>) => p.then((line) => typeof line === "string" && toast(line, "ok"), (e) => toast((e as Error).message, "error"));
  return (
    <>
      <span role="alert" className="small dl-fail">{failWords(dl)}</span>
      {dl.message?.startsWith("Not enough room:") && (
        <>
          <Browse label={tr("Choose another folder")} onPick={(path) => tell(invoke("set_models_folder", { path }))} />
          {id && (
            <Button size="sm" kind="ghost" icon="trash" onClick={() => tell(invoke("delete_model", { id }).then(() => tr("Deleted what was downloaded.")))}>
              {tr("Delete what was downloaded")}
            </Button>
          )}
        </>
      )}
      {dl.message?.startsWith("Ollama is ") && (
        <Button size="sm" icon="external" onClick={() => invoke("open_docs", { url: "https://ollama.com/download" }).catch((e) => toast((e as Error).message, "error"))}>
          {tr("Get Ollama")}
        </Button>
      )}
    </>
  );
}

/** The role a download fills and the value the app stores for it: an Ollama model thinks, as "ollama:<name>". */
/** The role a download fills and the value the app keeps: an Ollama model thinks on Ollama, GGUF files are run by
 *  Space Command itself ("this-pc:<id>"). */
export const chooseAs = (d: Downloadable): [Role, string] =>
  d.ollama ? ["brain", `ollama:${d.ollama}`] : d.files.some((f) => f.url.endsWith(".gguf")) ? ["brain", `this-pc:${d.id}`] : [d.role as Role, d.id];

export function useDownload(id: string): Download | undefined {
  const { app } = useApp();
  const [live, setLive] = useState<Download | undefined>();
  useEffect(() => listen("download", (d) => d.id === id && setLive({ done: d.done, total: d.total, status: d.status })), [id]);
  const st = app.downloads[id];
  if (!st) return undefined;
  return live && st.status !== "ready" && st.status !== "failed" ? live : st;
}

function StoreAction({ d }: { d: Downloadable }) {
  const { app } = useApp();
  const toast = useToast();
  const dl = useDownload(d.id);
  const [role, value] = chooseAs(d);
  const inUse = app.roles[role] === value;
  const act = (p: Promise<unknown>) => p.catch((e) => toast((e as Error).message, "error"));
  // A download that just finished: the bar fills, a tick settles in, then the Use button.
  const prev = useRef(dl?.status);
  const [settle, setSettle] = useState(false);
  useEffect(() => {
    const was = prev.current;
    prev.current = dl?.status;
    if (dl?.status !== "ready" || (was !== "downloading" && was !== "installing")) return;
    setSettle(true);
    const t = setTimeout(() => setSettle(false), 1100);
    return () => clearTimeout(t);
  }, [dl?.status]);
  return (
    <div className="store-act" onClick={(e) => e.stopPropagation()}>
      <AnimatePresence mode="wait" initial={false}>
        {settle ? (
          <motion.div key="settle" className="store-prog settle" initial={{ opacity: 1 }} animate={{ opacity: 1 }} exit={{ opacity: 0, scale: 0.96 }}>
            <span className="prog" role="progressbar" aria-label={tr("{name} downloaded", { name: d.name })} aria-valuenow={100}>
              <motion.span className="prog-fill" initial={{ width: "72%" }} animate={{ width: "100%" }} transition={{ duration: 0.3, ease: [0.3, 0.7, 0.2, 1] }} />
            </span>
            <motion.span className="settle-tick" initial={{ opacity: 0 }} animate={{ opacity: 1 }} transition={{ delay: 0.25, duration: 0.25 }}>
              <Icon name="check" size={13} />
            </motion.span>
            <span className="faint small">{tr("Ready")}</span>
          </motion.div>
        ) : !dl || dl.status === "failed" ? (
          <motion.div key="get" initial={{ opacity: 0, scale: 0.95 }} animate={{ opacity: 1, scale: 1 }} exit={{ opacity: 0, scale: 0.95 }}>
            {dl?.status === "failed" && <FailNote dl={dl} id={d.id} />}
            <Button size="sm" kind="primary" icon="download" onClick={() => act(invoke("download", { id: d.id }))}>
              {dl?.status === "failed" ? tr("Try again") : tr("Download")}
            </Button>
          </motion.div>
        ) : dl.status === "ready" ? (
          <motion.div key="use" initial={{ opacity: 0, scale: 0.95 }} animate={{ opacity: 1, scale: 1 }} exit={{ opacity: 0, scale: 0.95 }}>
            <Button size="sm" kind={inUse ? "secondary" : "primary"} icon={inUse ? "check" : undefined} disabled={inUse} onClick={() => act(invoke("choose", { role, id: d.id }).then(() => { const n = afterUse(role, app.roles); if (n) toast(n); }))}>
              {inUse ? tr("In use") : tr("Use")}
            </Button>
          </motion.div>
        ) : (
          <motion.div key="prog" className="store-prog" initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }}>
            <Progress value={dl.status === "installing" || !dl.total ? null : dl.done / dl.total} label={tr("Downloading {name}", { name: d.name })} />
            <span className="faint small">{dl.status === "installing" ? tr("Checking and installing") : !dl.total ? tr("Starting") : tr("{pct} of {size}", { pct: pct(dl.done / dl.total), size: mb(d.size_mb) })}</span>
            {dl.status !== "installing" && <Button size="sm" kind="ghost" icon="close" aria-label={tr("Cancel {name} download", { name: d.name })} onClick={() => act(invoke("cancel_download", { id: d.id }))} />}
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}

export function StoreRow({ d, onOpen }: { d: Downloadable; onOpen: () => void }) {
  const { fits } = speedHere(d, useHardware());
  return (
    <motion.div className="srow" {...hoverable}>
      <button className="srow-open" onClick={onOpen} aria-label={tr("{name} details", { name: d.name })} />
      <Logo logo={d.logo} name={d.name} size={44} />
      <div className="srow-main">
        <div className="srow-t">
          {d.name} <Pill>{d.role === "hear" ? tr("Hears") : d.role === "speak" ? tr("Speaks") : d.role === "vision" ? tr("Sees") : tr("Thinks")}</Pill>
          {d.badge && <Pill tone="accent">{tr(d.badge)}</Pill>}
        </div>
        <div className="srow-d">{tr(d.summary)}</div>
        <div className="srow-m faint">
          <span>{mb(d.size_mb)}</span>
          <span>{tr("needs {memory} memory", { memory: mb(d.ram_mb) })}</span>
          <span>{d.languages.slice(0, 2).map(language).join(", ")}</span>
          {fits && <span className={fits === "Fits this PC" ? "fit ok" : "fit warn"}>{tr(fits)}</span>}
        </div>
      </div>
      <StoreAction d={d} />
    </motion.div>
  );
}

export function DownloadSheet({ d, onClose }: { d: Downloadable | null; onClose: () => void }) {
  const { app } = useApp();
  const later = useLater();
  const hw = useHardware();
  const [keep, setKeep] = useState(d);
  const sheet = useSpring("sheet");
  useEffect(() => {
    if (d) setKeep(d);
  }, [d]);
  const x = d ?? keep;
  if (!x) return null;
  const { fits, speed } = speedHere(x, hw);
  const ready = app.downloads[x.id]?.status === "ready";
  return (
    <Sheet open={!!d} onClose={onClose} title={x.name} labelHidden width={620}>
      <div className="sheet-body">
        <div className="cs-head">
          <Logo logo={x.logo} name={x.name} size={56} />
          <div className="grow">
            <h3 className="cs-name">{x.name}</h3>
            <p className="muted cs-sum">{tr(x.summary)}</p>
          </div>
          <StoreAction d={x} />
        </div>
        <motion.dl className="facts" initial={{ opacity: 0 }} animate={{ opacity: 1, transition: sheet }}>
          <div>
            <dt>{tr("Size")}</dt>
            <dd>{mb(x.size_mb)}</dd>
          </div>
          <div>
            <dt>{tr("Memory needed")}</dt>
            <dd>{mb(x.ram_mb)}</dd>
          </div>
          <div>
            <dt>{tr("Graphics card")}</dt>
            <dd>{x.gpu ? tr(x.gpu) : tr("Not needed")}</dd>
          </div>
          <div>
            <dt>{tr("Licence")}</dt>
            <dd>{tr(x.licence)}</dd>
          </div>
          <div className="wide">
            <dt>{tr("Languages")}</dt>
            <dd>{x.languages.map(language).join(", ")}</dd>
          </div>
          <div className="wide">
            <dt>{tr("Speed on this PC")}</dt>
            <dd>
              {speed} · {fits && <span className={fits === "Fits this PC" ? "fit ok" : "fit warn"}>{tr(fits)} · </span>} <span className="faint">{tr("Estimate; measured after first use.")}</span>
            </dd>
          </div>
        </motion.dl>
        {x.details.length > 0 && (
          <ul className="abil">
            {x.details.map((t) => (
              <li key={t}>
                <Icon name="check" size={14} /> {tr(t)}
              </li>
            ))}
          </ul>
        )}
        {x.files.length > 0 && (
          <details className="files">
            <summary>{tr("Files and safety checks")}</summary>
            {x.files.map((f) => (
              <div key={f.url} className="mono file">
                {f.url.split("/").pop()} · {mb(Math.round(f.size / 1048576))}
                <br />
                <span className="faint">sha256 {f.sha256 || tr("not listed")}</span>
              </div>
            ))}
          </details>
        )}
        {ready && (
          <div className="sheet-actions">
            <span className="grow" />
            <Button kind="danger" icon="trash" onClick={() => (onClose(), later(tr("Deleted {name}.", { name: x.name }), () => invoke("delete_model", { id: x.id })))}>
              {tr("Delete from this PC")}
            </Button>
          </div>
        )}
      </div>
    </Sheet>
  );
}

// Catalog docs can hold a service address before the guide link; open the guide, never that address.
export const docsUrl = (d?: string) => d?.match(/https?:\/\/\S+/g)?.at(-1);
