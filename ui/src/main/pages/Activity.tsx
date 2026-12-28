import { useEffect, useState } from "react";
import { motion } from "motion/react";
import { invoke, listen, type HistoryItem, type Usage } from "../../shared/api";
import { useApp, useDates, useSpring } from "../../shared/store";
import { Button, Empty, Loading, Row, Search, Segmented, Swap } from "../../shared/ui";
import { EndPill, ReceiptSheet } from "./Work";
import type { Section } from "./Settings";
import { Page } from "../horizon/Page";
import "./pages.css";
import { num, said, t as tr, usd } from "../../lang";

type Tab = "history" | "speed" | "cost";

/** The part of a request that does the work: not the button that is called Act too. */
const stageName = (s: string) => (s === "Act" ? tr("Act ~ a stage of a request, beside Hear and Understand") : said(s));

export default function Activity({ openSettings }: { openSettings: (s: Section) => void }) {
  const [tab, setTab] = useState<Tab>("history");
  const [usage, setUsage] = useState<Usage | null>(null);
  const [failed, setFailed] = useState("");
  const read = () => invoke("usage").then((u) => (setUsage(u), setFailed("")), (e) => setFailed(e.message));
  useEffect(() => {
    read();
  }, []);
  return (
    <Page
      title={tr("History")}
      sub={tr("What happened, how fast, and what it cost.")}
      tools={
        <Segmented
          label={tr("Show ~ which ones")}
          value={tab}
          onChange={setTab}
          options={[
            { value: "history", label: tr("Requests"), icon: "history" },
            { value: "speed", label: tr("Speed"), icon: "speed" },
            { value: "cost", label: tr("Cost"), icon: "cost" },
          ]}
        />
      }
    >
      <Swap k={tab}>
          {tab === "history" && <History />}
          {tab !== "history" && !usage && !failed && <Loading text={tr("Loading activity")} />}
          {tab === "speed" && usage && <Speed usage={usage} />}
          {tab === "cost" && usage && <Cost usage={usage} openSettings={openSettings} />}
          {tab !== "history" && failed && <Empty title={tr("Could not load the numbers")} text={said(failed)} action={<Button onClick={read}>{tr("Try again")}</Button>} />}
        </Swap>
    </Page>
  );
}

function History() {
  const dt = useDates();
  const [q, setQ] = useState("");
  const [list, setList] = useState<HistoryItem[] | null>(null);
  const [open, setOpen] = useState<string | null>(null);
  const [failed, setFailed] = useState("");
  const [again, setAgain] = useState(0);
  useEffect(() => listen("forgotten", () => setAgain((n) => n + 1)), []);
  useEffect(() => {
    const t = setTimeout(() => invoke("history", { query: q }).then((h) => (setList(h), setFailed("")), (e) => setFailed(e.message)), 120);
    return () => clearTimeout(t);
  }, [q, again]);
  const days = new Map<string, HistoryItem[]>();
  for (const h of list ?? []) {
    const d = dt.date(h.when);
    days.set(d, [...(days.get(d) ?? []), h]);
  }
  return (
    <>
      <div className="bar">
        <Search value={q} onChange={setQ} label={tr("Search history")} placeholder={tr("Search history")} />
      </div>
      {!failed && !list && <Loading text={tr("Loading history")} />}
      {failed && <Empty title={tr("Could not load history")} text={said(failed)} action={<Button onClick={() => setAgain((n) => n + 1)}>{tr("Try again")}</Button>} />}
      {!failed && list && !list.length && <Empty title={q ? tr("Nothing matches") : tr("No history yet")} text={q ? tr("Try fewer words.") : tr("Requests you make appear here.")} />}
      {[...days].map(([d, items]) => (
        <section key={d} className="day">
          <h2 className="h2">{d}</h2>
          <div className="list">
            {items.map((h) => (
              <Row key={h.id} icon="receipt" title={h.text} detail={`${dt.time(h.when)} · ${tr("{n} s", { n: num(h.ms / 1000, 1) })} · ${h.usd > 0 ? tr("{money} estimated", { money: usd(h.usd, 3) }) : usd(h.usd, 3)}`} trail={<EndPill of={h} />} onClick={() => setOpen(h.id)} />
            ))}
          </div>
        </section>
      ))}
      <ReceiptSheet task={open} onClose={() => setOpen(null)} />
    </>
  );
}

function Speed({ usage }: { usage: Usage }) {
  const glide = useSpring("glide");
  if (!usage.speed.length) return <Empty title={tr("No speed yet")} text={tr("Finish a request to see how long each part took.")} />;
  const max = Math.max(...usage.speed.map((s) => s.p95_ms));
  return (
    <div className="speed">
      <div className="card speed-total">
        <span className="num">{tr("{n} s", { n: num((usage.usual_ms ?? 0) / 1000, 2) })}</span>
        <span className="muted">{tr("usual time for a whole request")}</span>
      </div>
      <div className="card">
        <h2 className="h2">{tr("Each stage")}</h2>
        <div className="bars-h" role="list">
          {usage.speed.map((s, i) => (
            <div key={s.stage} className="bh" role="listitem" aria-label={tr("{stage}: usually {p50_ms} milliseconds, slow cases {p95_ms}", { stage: stageName(s.stage), p50_ms: s.p50_ms, p95_ms: s.p95_ms })}>
              <span className="bh-l">{stageName(s.stage)}</span>
              <span className="bh-track">
                <motion.span className="bh-p95" initial={{ width: 0 }} animate={{ width: `${(s.p95_ms / max) * 100}%` }} transition={{ ...glide, delay: Math.min(i, 5) * 0.04 }} />
                <motion.span className="bh-p50" initial={{ width: 0 }} animate={{ width: `${(s.p50_ms / max) * 100}%` }} transition={{ ...glide, delay: Math.min(i, 5) * 0.04 + 0.05 }} />
              </span>
              <span className="bh-v mono">
                {num(s.p50_ms)} <span className="faint">{tr("/ {p95_ms} ms", { p95_ms: s.p95_ms })}</span>
              </span>
            </div>
          ))}
        </div>
        <p className="faint small legend">
          <span className="sw p50" /> {tr("usual")} <span className="sw p95" /> {tr("slow cases (1 in 20)")}
        </p>
      </div>
    </div>
  );
}

function Cost({ usage, openSettings }: { usage: Usage; openSettings: (s: Section) => void }) {
  const { app } = useApp();
  const dt = useDates();
  const glide = useSpring("glide");
  // The highest day fills the height; the limit joins when it is near enough to leave the days readable.
  const high = Math.max(...usage.days.map((d) => d.usd)), limit = app.settings.limits.daily_usd, near = limit <= high * 2;
  const max = (near ? Math.max(high, limit) : high) || 1, top = usage.days.findLastIndex((d) => d.usd === high && high > 0);
  const [at, setAt] = useState(usage.days.length - 1);
  const onKey = (e: React.KeyboardEvent<HTMLDivElement>) => {
    const d = { ArrowLeft: -1, ArrowRight: 1, Home: -1e9, End: 1e9 }[e.key];
    if (!d) return;
    e.preventDefault();
    const by = Math.abs(d) === 1 && document.documentElement.dir === "rtl" ? -d : d, k = Math.max(0, Math.min(usage.days.length - 1, at + by));
    setAt(k);
    (e.currentTarget.querySelectorAll(".col")[k] as HTMLElement).focus();
  };
  return (
    <div className="cost">
      <div className="cost-top">
        <div className="card">
          <span className="num">{usd(usage.today_usd)}</span>
          <span className="muted">{usage.today_usd > 0 ? tr("estimated today, limit {money}", { money: usd(app.settings.limits.daily_usd) }) : tr("today, limit {money}", { money: usd(app.settings.limits.daily_usd) })}</span>
        </div>
        <div className="card">
          <span className="num">{usd(usage.month_usd)}</span>
          <span className="muted">{tr("this month")}</span>
        </div>
        <div className="card cost-lim">
          <span className="muted">{tr("Limits stop work before it costs more than you allow.")}</span>
          <Button size="sm" icon="limits" onClick={() => openSettings("limits")}>
            {tr("Change limits")}
          </Button>
        </div>
      </div>
      <div className="card">
        <h2 className="h2">{tr("Last 14 days")}</h2>
        <div className="cols" role="list" onKeyDown={onKey}>
          {usage.days.map((d, i) => (
            <div key={d.date} className={`col ${i === top ? "top-day" : ""}`} role="listitem" tabIndex={i === at ? 0 : -1} onFocus={() => setAt(i)} title={tr("{date}: {money}, {n} task|{date}: {money}, {n} tasks", { date: dt.date(d.date), money: usd(d.usd, 3), n: d.tasks })} aria-label={tr("{date}: {money}, {n} task|{date}: {money}, {n} tasks", { date: dt.date(d.date), money: usd(d.usd, 3), n: d.tasks })}>
              <span className="col-track">
                <motion.span className="col-fill" initial={{ height: 0 }} animate={{ height: `${(d.usd / max) * 100}%` }} transition={{ ...glide, delay: Math.min(i, 8) * 0.025 }}>
                  <span className="col-v" aria-hidden="true">{usd(d.usd, 3)}</span>
                </motion.span>
              </span>
              <span className="col-l faint">{dt.day(d.date)}</span>
            </div>
          ))}
          {near && (
            <div className="col-lim" style={{ "--at": limit / max } as React.CSSProperties}>
              <span>
                {tr("Daily limit")} {usd(limit)}
              </span>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
