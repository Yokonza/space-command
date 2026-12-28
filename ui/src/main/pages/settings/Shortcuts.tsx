import { type Settings as S } from "../../../shared/api";
import { Button, Group, KeyRecorder, ONE_KEYS, Select, talkHelp, Setting } from "../../../shared/ui";
import { useS } from "./common";
import { t } from "../../../lang";

export function Shortcuts() {
  const { s, put } = useS();
  const k = s.keys;
  const all = Object.values(k);
  const row = (key: keyof S["keys"], label: string, help: string) => (
    <Setting label={label} help={help}>
      <KeyRecorder label={label} value={k[key]} taken={all.filter((x) => x !== k[key])} onChange={(v) => put(`keys.${key}`, v)} />
    </Setting>
  );
  return (
    <>
      <Group note={t("Click a shortcut, then press the new keys. Escape cancels. The app checks each one works before saving it.")}>
        <Setting label={t("Talk")} help={talkHelp(s.voice.mode)}>
          <Select
            label={t("Talk key")}
            value={k.talk in ONE_KEYS ? k.talk : "combo"}
            onChange={(v) => put("keys.talk", v === "combo" ? (["ctrl+shift+space", "ctrl+alt+k", "ctrl+shift+k"].find((c) => !all.includes(c)) ?? "ctrl+alt+j") : v)}
            options={[...Object.entries(ONE_KEYS).filter(([v]) => !all.includes(v) || v === k.talk).map(([value, label]) => ({ value, label })), { value: "combo", label: t("Keys together") }]}
            width={170}
          />
          {!(k.talk in ONE_KEYS) && <KeyRecorder label={t("Talk")} value={k.talk} taken={all.filter((x) => x !== k.talk)} onChange={(v) => put("keys.talk", v)} />}
        </Setting>
        <Setting label={t("Stop with Escape")} help={t("Press Escape twice within a second to stop what it is doing.")}>
          <span className="small">{t("Always on")}</span>
        </Setting>
        {row("bar", t("Type ~ open the typing bar"), t("Opens the typing bar."))}
        {row("stop", t("Stop"), t("Stops everything at once. Only you change it, here or in your own words."))}
        {row("pause", t("Pause"), t("Pauses listening and acting. Press again to resume. Needs a normal key, not only ctrl or alt."))}
        {row("show", t("Open this window"), t("Brings this window to the front."))}
        {row("dictate", t("Dictation"), t("Starts and ends writing what you say. Off until you choose keys."))}
        {k.dictate && (
          <Setting label={t("Dictation without a shortcut")}>
            <Button size="sm" onClick={() => put("keys.dictate", "")}>{t("Turn the shortcut off")}</Button>
          </Setting>
        )}
      </Group>
    </>
  );
}
