import { useEffect, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import { invoke, listen, type AppState, type Mic } from "../../../shared/api";
import { useApp } from "../../../shared/store";
import { Icon, hoverable } from "../../../shared/icons";
import { Button, ONE_KEYS, Select, Switch, useToast } from "../../../shared/ui";
import { downloads } from "../../catalog";
import { failWords } from "../Connections";
import { said, size, t } from "../../../lang";

/** A light PC: Moonshine base v2 hears (about 340 MB; a fifth fewer words wrong than tiny, A7) and Piper medium speaks. Parakeet (about 960 MB while hearing) or Kokoro (about 680 MB
 *  while speaking) would take the app over its 1.1 GB limit (docs/BENCHMARK.md, "Hearing models (18 Dec)"). */
const MOONSHINE = "moonshine-base-v2";
/** A slow processor: the smallest ear. */
const TINY = "moonshine-tiny-int8";
/** Over 8 GB (not light): Parakeet, which made a third of Moonshine tiny's errors on 60 PC orders, 95 ms median (r33c). */
const PARAKEET = "parakeet-tdt-0.6b-v3-int8";
const PIPER = "piper-kristin-medium";

export const isLight = (setting: string | undefined, ramMb: number) => setting === "on" || (setting !== "off" && ramMb > 0 && ramMb <= 8192);

/** What to download. Piper brings its own word list, so Kokoro is not needed. */
export const VOICE = [MOONSHINE, PIPER];

/** Two cores (four threads) or fewer, whatever its memory: Piper's first word took 4 s there (r39o). */
export const isSlow = (threads = 0) => threads > 0 && threads <= 4;

/** What this PC downloads: the tiny ear on a slow PC, Moonshine base on a light one, Parakeet on the rest. A slow PC speaks with Windows' own
 *  voice, ready in half a second; Piper stays in Connections for whoever wants it. */
export const voiceFor = (light: boolean, slow = false) => [slow ? TINY : light ? MOONSHINE : PARAKEET, ...(slow ? [] : [PIPER])];

/** Roles the downloaded pair should fill now: ready on disk, and that role still empty. */
export function voicePicks(app: Pick<AppState, "roles" | "downloads">, ids = VOICE) {
  const [hear, speak] = ids;
  const pair: ["hear" | "speak", string][] = [["hear", hear], ["speak", speak]];
  return pair.filter(([role, id]) => id && app.downloads[id]?.status === "ready" && !app.roles[role]);
}

export function VoiceStep({ light = true, slow = false }: { light?: boolean; slow?: boolean }) {
  const { app, set } = useApp();
  const toast = useToast();
  const ids = voiceFor(light, slow);
  const pair = ids.map((id) => app.downloads[id]?.status);
  const busy = pair.some((s) => s === "downloading" || s === "installing");
  // A canceled download is not a failure: the button simply offers it again.
  const failed = ids.filter((id) => app.downloads[id]?.status === "failed" && app.downloads[id].message !== "Canceled.");
  const mb = ids.reduce((n, id) => n + (downloads.find((d) => d.id === id)?.size_mb ?? 0), 0);
  // An empty talk key turns the talk shortcut off in Hands, and the app will not listen.
  const speak = app.settings.keys.talk !== "";
  const setSpeak = (on: boolean) => {
    if (!on) return void set("keys.talk", "").then(() => set("voice.mode", "hold"));
    set("keys.talk", "rightctrl");
  };
  const [mics, setMics] = useState<Mic[]>([]);
  const [heard, setHeard] = useState("");
  const [holding, setHolding] = useState(false);
  const [note, setNote] = useState("");
  useEffect(() => {
    invoke("mics").then(setMics);
    return listen("heard", (h) => setHeard(h.text));
  }, []);
  // Windows' own voice needs no download: it takes the empty speaking job at once.
  useEffect(() => {
    if (slow && !app.roles.speak) invoke("choose", { role: "speak", id: "windows-voices" }).catch((e) => toast(e.message, "error"));
  }, [slow]); // eslint-disable-line react-hooks/exhaustive-deps
  // Once the pair is on this PC, it hears and speaks without another click.
  const picks = voicePicks(app, ids);
  useEffect(() => {
    picks.forEach(([role, id]) => invoke("choose", { role, id }).catch((e) => toast(e.message, "error")));
  }, [picks.map((p) => p[0]).join()]);
  const getFirst = busy ? t("Wait for the download above to finish, then try again.") : t("Get the voice above, then try again.");
  const talk = (down: boolean) => {
    if (down && !app.roles.hear) return setNote(`${t("Nothing can hear you yet.")} ${getFirst}`);
    setHolding(down);
    invoke("talk", { down }).catch((e) => toast(e.message, "error"));
  };
  const sample = () => {
    if (!app.roles.speak) return setNote(`${t("No speaking voice yet.")} ${getFirst}`);
    setNote(t("Playing a sample."));
    invoke("say", { text: "Hello. This is how I sound." }).catch((e) => setNote(said(e.message)));
  };
  return (
    <div className="fr-wide narrow">
      <h1 className="fr-h">{t("Set up voice")}</h1>
      <p className="sub">{t("Both are optional. Captions stay on either way.")}</p>
      {!pair.every((s) => s === "ready") && (
        <div className="fr-sw">
          <div>
            <strong>{busy ? t("Downloading voice") : t("Voice on this PC")}</strong>
            <span className="faint">{t("Hears you in English and reads replies aloud. Small, free and private: {size}.", { size: size(mb) })}</span>
          </div>
          {busy ? (
            <Button kind="ghost" onClick={() => ids.forEach((id) => invoke("cancel_download", { id }))}>
              {t("Cancel")}
            </Button>
          ) : (
            <Button icon="download" onClick={() => ids.filter((id) => app.downloads[id]?.status !== "ready").forEach((id) => invoke("download", { id }).catch((e) => toast(e.message, "error")))}>
              {failed.length ? t("Retry") : t("Get the voice")}
            </Button>
          )}
        </div>
      )}
      {!busy && failed.length > 0 && (
        <p role="alert" className="small dl-fail">
          {failed.map((id) => failWords(app.downloads[id])).join(" ")}
        </p>
      )}
      <div className="fr-sw">
        <div>
          <strong>{t("Let me speak")}</strong>
          <span className="faint">{t("The microphone is on only after you press your talk key, {key}. Off turns both off.", { key: ONE_KEYS[app.settings.keys.talk] ?? app.settings.keys.talk })}</span>
        </div>
        <Switch label={t("Let me speak")} on={speak} onChange={setSpeak} />
      </div>
      <AnimatePresence initial={false}>
        {speak && (
          <motion.div className="fr-mic" initial={{ opacity: 0, height: 0 }} animate={{ opacity: 1, height: "auto" }} exit={{ opacity: 0, height: 0 }}>
            <motion.button className={`mic big ${holding ? "on" : ""}`} aria-label={t("Hold to test the microphone")} aria-pressed={holding} {...hoverable} whileTap={{ scale: 0.95 }} onPointerDown={() => talk(true)} onPointerUp={() => holding && talk(false)} onPointerLeave={() => holding && talk(false)} onKeyDown={(e) => e.key === " " && !e.repeat && (e.preventDefault(), talk(true))} onKeyUp={(e) => e.key === " " && talk(false)}>
              <Icon name="mic" size={20} />
            </motion.button>
            <Select label={t("Microphone")} value={app.settings.voice.mic ?? "default"} onChange={(v) => set("voice.mic", v === "default" ? null : v)} options={[{ value: "default", label: t("Windows default") }, ...mics.filter((m) => m.id !== "default").map((m) => ({ value: m.id, label: m.name }))]} width={240} />
            <span className="faint small">{t("Hold the button and say “What time is it?”")}</span>
            <p className="fr-heard" aria-live="polite">
              {heard || <span className="faint">{t("Your words appear here.")}</span>}
            </p>
          </motion.div>
        )}
      </AnimatePresence>
      <div className="fr-sw">
        <div>
          <strong>{t("Read replies aloud")}</strong>
          <span className="faint">{t("Off means replies are shown, not spoken.")}</span>
        </div>
        <Button size="sm" icon="play" onClick={sample}>
          {t("Hear a sample voice")}
        </Button>
        <Switch label={t("Read replies aloud")} on={app.settings.voice.speak_replies} onChange={(v) => set("voice.speak_replies", v)} />
      </div>
      <p className="faint small fr-note" role="status">
        {note}
      </p>
    </div>
  );
}
