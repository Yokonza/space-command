import { useEffect, useMemo, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import { invoke, type AppState } from "../../shared/api";
import { useApp } from "../../shared/store";
import { Icon, hoverable } from "../../shared/icons";
import { Button, Empty, Pill, Search, Segmented, Swap, Select } from "../../shared/ui";
import { connectors, downloads } from "../catalog";
import type { Connector, Downloadable } from "../../catalog/types";
import { Logo } from "../Logo";
import { nameOf, profileLine } from "./Home";
import { Page } from "../horizon/Page";
import "./pages.css";
import { screenOnly, statusInfo } from "./connections/common";
import { ConnectorSheet, isConn } from "./connections/Services";
import { DownloadSheet, StoreRow } from "./connections/OnThisPC";
import { AddOwnModel } from "./connections/LocalModels";
import { OnYourPC, useFound } from "./connections/Setup";
import { language, t as tr } from "../../lang";
export { AGENT_NOTE, isConn, BrainPick, defaultModel, bestModel, ModelPick } from "./connections/Services";
export { useHardware, speedHere, failWords, FailNote, chooseAs, useDownload } from "./connections/OnThisPC";
export { statusInfo, screenOnly, afterUse, worked } from "./connections/common";

type Kind = Connector["kind"];
type Filter = "all" | "ready" | "local" | "attention";

const TABS: { value: Kind; label: string; icon: "apps" | "model" | "voice" | "agents" }[] = [
  { value: "app", label: "Apps", icon: "apps" },
  { value: "model", label: "AI models", icon: "model" },
  { value: "voice", label: "Voice", icon: "voice" },
  { value: "agent", label: "Agents", icon: "agents" },
];
const FIND: Record<Kind, string> = { app: "Search apps", model: "Search AI models", voice: "Search voice", agent: "Search agents" }; // shown through t()

/** Can this brain see pictures? Unknown ids are given the benefit of the doubt. A folder model only sees through its separate vision role. */
function sees(id: string) {
  if (id.startsWith("this-pc:")) return false;
  const d = downloads.find((x) => x.id === id);
  if (d) return d.role === "vision";
  const c = connectors.find((x) => x.id === id.split(":")[0]);
  return !c || !!c.roles?.includes("vision");
}

/** Honest notes on what is missing, each saying what to choose. */
export function missingNotes({ roles, downloads: got, settings }: Pick<AppState, "roles" | "downloads" | "settings">) {
  const notes: string[] = [];
  // With no role chosen the app hears with any downloaded hearing model, and speaks (Windows voices at least) only when replies are read aloud.
  const canHear = roles.hear || downloads.some((d) => d.role === "hear" && got[d.id]?.status === "ready");
  if (!canHear) notes.push(tr("To talk to it, choose a way to hear you in Voice."));
  if (!settings.voice.speak_replies) notes.push(tr("To hear replies, turn on Answer aloud when I speak in Settings, Voice."));
  if (roles.brain && !roles.vision && !sees(roles.brain)) notes.push(tr("{name} cannot see pictures, so it reads the screen through its controls only. To let it see, choose a model that sees in AI models.", { name: nameOf(roles.brain) ?? "" }));
  return notes;
}

export default function Connections({ tab = "app" }: { tab?: Kind }) {
  const { app } = useApp();
  const [kind, setKind] = useState<Kind>(tab);
  const [view, setView] = useState<"services" | "store">("services");
  const [layout, setLayout] = useState<"grid" | "list">("grid");
  const [q, setQ] = useState("");
  const [filter, setFilter] = useState<Filter>("all");
  const [open, setOpen] = useState<Connector | null>(null);
  const [openD, setOpenD] = useState<Downloadable | null>(null);
  const [found, look] = useFound();
  const hasStore = kind === "model" || kind === "voice";
  const showStore = hasStore && view === "store";
  // Voice models already in the models folder show as installed, with no download.
  useEffect(() => {
    if (kind === "voice") invoke("find_models").catch(() => undefined);
  }, [kind]);

  const items = useMemo(() => {
    const s = q.trim().toLowerCase();
    return connectors.filter((c) => {
      if (c.kind !== kind || c.unsupported) return false;
      if (s && ![c.name, c.summary, tr(c.summary), ...c.abilities, ...c.abilities.map((a) => tr(a))].join(" ").toLowerCase().includes(s)) return false;
      const st = app.connections[c.id]?.status;
      if (filter === "ready") return st === "ready";
      if (filter === "local") return c.local;
      if (filter === "attention") return st === "reconnect" || st === "offline" || st === "limited" || st === "setup";
      return true;
    });
  }, [kind, q, filter, app.connections]);

  const store = useMemo(() => {
    const s = q.trim().toLowerCase();
    const roles = kind === "voice" ? ["hear", "speak"] : ["brain", "vision"];
    return downloads.filter((d) => roles.includes(d.role) && (!s || [d.name, d.summary, tr(d.summary), ...d.languages, ...d.languages.map(language)].join(" ").toLowerCase().includes(s)) && (filter !== "ready" || app.downloads[d.id]?.status === "ready"));
  }, [kind, q, filter, app.downloads]);

  return (
    <Page
      title={tr("Connections")}
      sub={profileLine(app.roles, app.settings.privacy.send_screen)}
      tools={
        <>
      <div className="bar">
        <Segmented
          label={tr("Kind")}
          value={kind}
          onChange={(k) => {
            setKind(k);
            setView("services");
          }}
          options={TABS.map((x) => ({ ...x, label: tr(x.label) }))}
        />
        <span className="grow" />
        <AnimatePresence initial={false}>
          {hasStore && (
            <motion.div initial={{ opacity: 0, scale: 0.96 }} animate={{ opacity: 1, scale: 1 }} exit={{ opacity: 0, scale: 0.96 }}>
              <Segmented
                label={tr("Where it runs")}
                size="sm"
                value={view}
                onChange={setView}
                options={[
                  { value: "services", label: tr("Services"), icon: "globe" },
                  { value: "store", label: tr("On this PC"), icon: "download" },
                ]}
              />
            </motion.div>
          )}
        </AnimatePresence>
      </div>
      <div className="bar">
        <div className="grow">
          <Search value={q} onChange={setQ} label={tr(FIND[kind])} placeholder={tr(FIND[kind])} />
        </div>
        <Select
          label={tr("Show ~ which ones")}
          value={filter}
          onChange={setFilter}
          width={170}
          options={[
            { value: "all", label: tr("All") },
            { value: "ready", label: showStore ? tr("Downloaded") : tr("Ready") },
            ...(showStore
              ? []
              : [
                  { value: "local" as Filter, label: tr("On this PC") },
                  { value: "attention" as Filter, label: tr("Needs attention") },
                ]),
          ]}
        />
        {!showStore && (
          <Segmented
            label={tr("Layout")}
            size="sm"
            value={layout}
            onChange={setLayout}
            options={[
              { value: "grid", label: tr("Grid"), icon: "grid" },
              { value: "list", label: tr("List"), icon: "list" },
            ]}
          />
        )}
      </div>
        </>
      }
    >
      {missingNotes(app).length > 0 && <p className="missing">{missingNotes(app).join(" ")}</p>}
      {kind === "model" && <OnYourPC found={found} look={look} />}
      <Swap k={kind + view + layout}>
          {showStore ? (
            store.length ? (
              <>
                <AddOwnModel kind={kind === "model" ? "model" : "voice"} />
                <div className="store">
                {store.map((d) => (
                  <StoreRow key={d.id} d={d} onOpen={() => setOpenD(d)} />
                ))}
                </div>
              </>
            ) : (
              <Empty title={tr("Nothing matches")} text={tr("Try another word or show all.")} action={<Button size="sm" onClick={() => (setQ(""), setFilter("all"))}>{tr("Show all")}</Button>} />
            )
          ) : items.length ? (
            <div className={layout === "grid" ? "cgrid" : "list"}>
              {items.map((c) => (
                <ConnCard key={c.id} c={c} layout={layout} onOpen={() => setOpen(c)} />
              ))}
            </div>
          ) : (
            <Empty title={tr("Nothing matches")} text={tr("Try another word or show all.")} action={<Button size="sm" onClick={() => (setQ(""), setFilter("all"))}>{tr("Show all")}</Button>} />
          )}
        </Swap>

      <ConnectorSheet c={open} onClose={() => setOpen(null)} here={Array.isArray(found) ? found.find((f) => f.id === open?.id) : undefined} look={look} />
      <DownloadSheet d={openD} onClose={() => setOpenD(null)} />
    </Page>
  );
}

function ConnCard({ c, layout, onOpen }: { c: Connector; layout: "grid" | "list"; onOpen: () => void }) {
  const { app } = useApp();
  const st = app.connections[c.id];
  const inUse = Object.values(app.roles).some((r) => isConn(r, c.id));
  const pill = st ? <Pill tone={statusInfo[st.status].tone}>{tr(statusInfo[st.status].label)}</Pill> : screenOnly(c) ? <Pill tone="plain">{tr("Works on screen")}</Pill> : null; // r33v: no "On this PC" on a card for something not on this PC yet
  return (
    <motion.button className={layout === "grid" ? "ccard" : "row row-b"} {...hoverable} whileTap={{ scale: 0.985 }} onClick={onOpen}>
      <Logo logo={c.logo} name={c.name} size={layout === "grid" ? 40 : 32} />
      <span className="ccard-main">
        <span className="ccard-t">
          {tr(c.name)}
          {inUse && <Pill tone="accent">{tr("In use")}</Pill>}
        </span>
        <span className="ccard-d">{tr(c.summary)}</span>
      </span>
      <span className="ccard-trail">
        {pill}
        <Icon name="chevronRight" size={15} />
      </span>
    </motion.button>
  );
}
