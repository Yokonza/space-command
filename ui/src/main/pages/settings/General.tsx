import { useEffect, useRef, useState } from "react";
import { invoke } from "../../../shared/api";
import { Browse, Button, Field, Group, More, Segmented, Select, Setting, Switch, useAsk, useToast } from "../../../shared/ui";
import { useS } from "./common";
import Scheduled from "../Scheduled";
import { said, t } from "../../../lang";

function ForgetHistory() {
  const [asking, ask] = useAsk();
  const toast = useToast();
  const forget = async () => {
    if (!(await ask(t("Delete your history?"), t("Every request, its receipt and its answer go, and what Undo could take back. What you spent, your routines and your memory stay. This cannot be undone.") + " " + t("The rows done of a table that is not finished stay noted."), t("Delete")))) return;
    invoke("forget_history").then(() => toast(t("Your history is deleted."), "ok"), (e) => toast(e.message, "error"));
  };
  return (
    <Setting label={t("Delete my history")} help={t("A task that runs now goes on and is kept.")}>
      {asking}
      <Button size="sm" onClick={forget}>{t("Delete")}</Button>
    </Setting>
  );
}

export function General() {
  const { s, put } = useS();
  return (
    <>
      <Group>
        <Setting label={t("Start with Windows")} help={t("Waits quietly in the tray. The microphone stays off until you use your key.")}>
          <Switch label={t("Start with Windows")} on={s.general.start_with_windows} onChange={(v) => put("general.start_with_windows", v)} />
        </Setting>
        <Setting label={t("Notifications")} help={t("When a long task finishes or needs you, while this window is closed.")}>
          <Switch label={t("Notifications")} on={s.general.notifications} onChange={(v) => put("general.notifications", v)} />
        </Setting>
        <Setting label={t("Sounds")} help={t("A soft sound when it starts and stops listening.")}>
          <Switch label={t("Sounds")} on={s.general.sounds} onChange={(v) => put("general.sounds", v)} />
        </Setting>
      </Group>
      <Scheduled />
      <Group title={t("Tasks")}>
        <Setting label={t("Wake this PC for tasks")} help={t("A sleeping PC wakes up when a scheduled request is due.")}>
          <Switch label={t("Wake this PC for tasks")} on={s.general.wake_for_tasks ?? false} onChange={(v) => put("general.wake_for_tasks", v)} />
        </Setting>
      </Group>
      <Updates />
      <More>
      <Group title={t("History")}>
        <Setting label={t("Keep history for")}>
          <Select
            label={t("Keep history for")}
            value={String(s.general.keep_history_days)}
            onChange={(v) => put("general.keep_history_days", Number(v))}
            options={[
              { value: "0", label: t("Off") },
              { value: "7", label: t("7 days") },
              { value: "30", label: t("30 days") },
              { value: "90", label: t("90 days") },
              { value: "365", label: t("A year") },
            ]}
          />
        </Setting>
        <ForgetHistory />
      </Group>
      <Group title={t("Slower PCs")}>
        <Setting label={t("Light mode")} help={t("Draws without the graphics card and uses about 130 MB less memory. Auto turns it on when this PC has 8 GB of memory or less. Takes effect the next time Space Command starts.")}>
          <Segmented
            label={t("Light mode")}
            size="sm"
            value={s.general.light ?? "auto"}
            onChange={(v) => put("general.light", v)}
            options={[
              { value: "auto", label: t("Auto") },
              { value: "on", label: t("On") },
              { value: "off", label: t("Off") },
            ]}
          />
        </Setting>
        <Setting label={t("Keep the model ready")} help={t("For a model on this PC and Claude or ChatGPT: the first word comes at once. Off frees its memory after 10 minutes without use. Auto keeps it ready when this PC has more than 16 GB of memory.")}>
          <Segmented
            label={t("Keep the model ready")}
            size="sm"
            value={s.general.keep_ready ?? "auto"}
            onChange={(v) => put("general.keep_ready", v)}
            options={[
              { value: "auto", label: t("Auto") },
              { value: "on", label: t("On") },
              { value: "off", label: t("Off") },
            ]}
          />
        </Setting>
      </Group>
      <ModelsFolder />
      <Group title={t("Motion")}>
        <Setting label={t("Animation")} help={t("Gentle keeps fades and drops the bounce. Off keeps only short fades.")}>
          <Segmented
            label={t("Animation")}
            size="sm"
            value={s.motion}
            onChange={(v) => put("motion", v)}
            options={[
              { value: "full", label: t("Full ~ all animation") },
              { value: "gentle", label: t("Gentle") },
              { value: "off", label: t("Off") },
            ]}
          />
        </Setting>
      </Group>
      </More>
    </>
  );
}

/** Where downloaded models live. Models of the catalog already in a chosen folder are found and checked, not downloaded. */
function ModelsFolder() {
  const toast = useToast();
  const [dir, setDir] = useState<string | null>(null);
  const [edit, setEdit] = useState<string | null>(null);
  const change = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    invoke("models_folder").then(setDir, () => undefined);
  }, []);
  // Focus goes back to Change when the edit row closes.
  const close = () => (setEdit(null), requestAnimationFrame(() => change.current?.focus()));
  const save = (path = edit ?? "") =>
    invoke("set_models_folder", { path }).then(
      (line) => (close(), invoke("models_folder").then(setDir), toast(line, "ok")),
      (e) => toast((e as Error).message, "error"),
    );
  return (
    <Group title={t("Models")} note={t("AI and voice models you download live in this folder. Choose a folder that already has models, and they are checked and used with no download.")}>
      <Setting label={t("Models folder")} help={<span style={{ overflowWrap: "anywhere" }}>{dir ?? t("Loading")}</span>}>
        <Button ref={change} size="sm" onClick={() => setEdit(dir ?? "")}>
          {t("Change")}
        </Button>
        <Button size="sm" icon="external" onClick={() => invoke("open_models_folder").catch((e) => toast((e as Error).message, "error"))}>
          {t("Open")}
        </Button>
      </Setting>
      {edit !== null && (
        <div className="add-row stack">
          <div className="add-row">
            <Field label={t("New models folder")} hideLabel placeholder={t("Full folder path, for example D:\\Models")} value={edit} onChange={setEdit} onEnter={() => save()} autoFocus />
            <Browse start={dir} onPick={save} />
            <Button size="sm" kind="primary" disabled={!edit.trim()} onClick={() => save()}>
              {t("Use this folder")}
            </Button>
            <Button size="sm" kind="ghost" onClick={close}>
              {t("Cancel")}
            </Button>
          </div>
          <p className="faint small">{t("Models in the old folder stay there. Move them over, or download them again.")}</p>
        </div>
      )}
    </Group>
  );
}

/** r36n: the daily look for a new version, and the one that is ready to go in. */
function Updates() {
  const { s, put } = useS();
  const toast = useToast();
  const [ready, setReady] = useState<{ version: string; notes: string[] } | { off: string } | null>(null);
  useEffect(() => {
    invoke("update_ready").then(setReady, () => undefined);
  }, []);
  if (ready && "off" in ready)
    return (
      <Group title={t("Updates")}>
        <p className="faint small">{said(ready.off)}</p>
      </Group>
    );
  return (
    <Group title={t("Updates")}>
      <Setting label={t("Look for updates")} help={s.privacy.device_only ? t("Not while Only this PC is on. Check for updates still looks when you press it.") : t("Once a day. A new version loads in the background and goes in when you close the app.")}>
        <Switch label={t("Look for updates")} on={s.general.auto_update ?? true} onChange={(v) => put("general.auto_update", v)} />
      </Setting>
      {ready && (
        <Setting label={t("Version {version} is ready", { version: ready.version })} help={ready.notes.map((n) => <span key={n} style={{ display: "block" }}>{n}</span>)}>
          <Button size="sm" onClick={() => invoke("update_now").catch((e) => toast((e as Error).message, "warn"))}>
            {t("Update now")}
          </Button>
        </Setting>
      )}
    </Group>
  );
}
