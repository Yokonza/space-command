import { useEffect, useState } from "react";
import { invoke, type Usage } from "../../../shared/api";
import { useDates } from "../../../shared/store";
import { Browse, Button, Field, Group, More, Row, Segmented, Setting, Switch } from "../../../shared/ui";
import { same, useS } from "./common";
import { said, t } from "../../../lang";

export function Privacy() {
  const { s, put } = useS();
  return (
    <>
    <Group note={t("What it may see and send. Listening is set in Voice, acting in Control and safety.")}>
      <Setting label={t("Only this PC")} help={t("Uses only AI and voices on this PC itself. Cloud AIs, online voices, web search, coding agents and connected tools stay off. Downloads and links you start yourself still go online.")}>
        <Switch label={t("Only this PC")} on={s.privacy.device_only} onChange={(v) => put("privacy.device_only", v)} />
      </Setting>
      <Setting label={t("What it may see")} help={s.privacy.send_screen === "never" ? t("It cannot see your screen.") : s.privacy.send_screen === "window" ? t("One window at a time, read only.") : t("Your whole screen when a task needs it.")}>
        <Segmented
          label={t("What it may see")}
          size="sm"
          value={s.privacy.send_screen}
          onChange={(v) => put("privacy.send_screen", v)}
          options={[
            { value: "never", label: t("Nothing") },
            { value: "window", label: t("One window") },
            { value: "screen", label: t("Screen") },
          ]}
        />
      </Setting>
    </Group>
      <WhoGetsWhat />
    <More>
      <Group>
        <Setting label={t("Show in recordings and sharing")} help={t("Show Space Command in screen recordings and screen sharing. Its own pictures of your screen still leave it out.")}>
          <Switch label={t("Show in recordings and sharing")} on={s.privacy.show_in_capture} onChange={(v) => put("privacy.show_in_capture", v)} />
        </Setting>
      </Group>
      <Folders />
    </More>
    </>
  );
}

/** r33m 5, r33w: each AI call of the last requests, to whom (the brain or the seeing AI), when and how large. */
function WhoGetsWhat() {
  const [sent, setSent] = useState<Usage["sent"]>();
  const dt = useDates();
  useEffect(() => {
    invoke("usage").then((u) => setSent(u.sent ?? []));
  }, []);
  return (
    <Group title={t("Who gets what")} note={t("Each AI call of your last requests: to whom, when, and how much it sent. Online voices and web searches are not listed.")}>
      <div role="list" aria-label={t("Who gets what")}>
        {sent?.length === 0 && <Row as="div" title={t("No AI call in the history kept.")} />}
        {sent?.map((s, i) => (
          <div role="listitem" key={i}>
            <Row as="div" icon="send" title={said(s.line)} detail={dt.when(s.when)} />
          </div>
        ))}
      </div>
    </Group>
  );
}

const KNOWN_FOLDERS = ["Documents", "Desktop", "Downloads", "Pictures", "Music", "Videos"]; // shown through t()
const FULL_PATH = /^[a-zA-Z]:\\/;

/** Idea 5: Always, Ask or Never per folder, for file steps and the file finder. Hands enforces it. */
export function Folders() {
  const { s, put } = useS();
  const [add, setAdd] = useState("");
  const p = s.privacy;
  const of = (f: string) => (p.never.some((x) => same(x, f)) ? "never" : p.always.some((x) => same(x, f)) ? "always" : "ask");
  const choose = (f: string, v: string) => {
    put("privacy.always", [...p.always.filter((x) => !same(x, f)), ...(v === "always" ? [f] : [])]);
    put("privacy.never", [...p.never.filter((x) => !same(x, f)), ...(v === "never" ? [f] : [])]);
  };
  const plus = (path = add) => {
    const f = path.trim().replace(/[\\/]+$/, "");
    if (FULL_PATH.test(f) && ![...KNOWN_FOLDERS, ...p.folders].some((x) => same(x, f))) put("privacy.folders", [...p.folders, f]);
    setAdd("");
  };
  const remove = (f: string) => {
    put("privacy.folders", p.folders.filter((x) => x !== f));
    choose(f, "ask");
  };
  return (
    <Group title={t("Folders")} note={t("For file steps and finding files. Ask asks once per task. Never means it does not list, read or touch that folder. Deleting asks, unless you named the file or use Full access.")}>
      {[...KNOWN_FOLDERS, ...p.folders].map((f) => (
        <Setting key={f} label={KNOWN_FOLDERS.includes(f) ? t(f) : f}>
          {p.folders.includes(f) && (
            <Button size="sm" kind="ghost" icon="close" onClick={() => remove(f)}>
              {t("Remove")}
            </Button>
          )}
          <Segmented
            label={t("Access to {name}", { name: KNOWN_FOLDERS.includes(f) ? t(f) : f })}
            size="sm"
            value={of(f)}
            onChange={(v) => choose(f, v)}
            options={[
              { value: "always", label: t("Always") },
              { value: "ask", label: t("Ask ~ me first") },
              { value: "never", label: t("Never") },
            ]}
          />
        </Setting>
      ))}
      <div className="add-row">
        <Field label={t("Add a folder")} hideLabel placeholder={t("Full folder path, for example D:\\Work")} value={add} onChange={setAdd} onEnter={() => plus()} />
        <Browse onPick={plus} />
        <Button size="sm" icon="plus" disabled={!FULL_PATH.test(add.trim())} onClick={() => plus()}>
          {t("Add")}
        </Button>
      </div>
    </Group>
  );
}
