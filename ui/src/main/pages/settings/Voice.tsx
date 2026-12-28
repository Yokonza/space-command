import { useEffect, useState } from "react";
import { invoke, type Mic } from "../../../shared/api";
import { Button, Field, Group, More, Progress, Segmented, Select, Setting, Slider, Switch, useToast } from "../../../shared/ui";
import { FailNote, useDownload } from "../Connections";
import { downloads } from "../../catalog";
import { useS } from "./common";
import { LANGS, MANY, ear, earFor, hears, langName } from "./ear";
import { language, listed, num, pct, t as tr } from "../../../lang";

const WAKE = downloads.find((d) => d.role === "wake"); // none while the wake word is not in this version

export function Voice() {
  const { s, put, app } = useS();
  const toast = useToast();
  const [mics, setMics] = useState<Mic[]>([]);
  const [terms, setTerms] = useState(s.voice.terms.join(", "));
  const [phrases, setPhrases] = useState(s.voice.wake_phrases.join(", "));
  const dl = useDownload(WAKE?.id ?? "");
  const getWake = () => WAKE && invoke("download", { id: WAKE.id }).catch((e) => toast(e.message, "error"));
  useEffect(() => {
    invoke("mics").then(setMics);
  }, []);
  // r36p: the hearing model in use does not hear the chosen language: one sentence, one button that gets and uses one that does.
  const cur = ear(app);
  const fit = hears(cur, s.voice.language) ? undefined : earFor(s.voice.language);
  const fitDl = useDownload(fit?.id ?? "");
  const [getting, setGetting] = useState(false);
  const pickFit = () => fit && invoke("choose", { role: "hear", id: fit.id }).catch((e) => toast(e.message, "error"));
  // r39b: a failed try keeps `getting`: its reason shows, the button tries again, and what comes is used.
  const coming = getting && fitDl?.status !== "failed";
  useEffect(() => {
    if (!getting || fitDl?.status !== "ready") return;
    setGetting(false);
    pickFit();
  }, [getting, fitDl?.status]);
  const getFit = () => {
    if (fitDl?.status === "ready") return void pickFit();
    setGetting(true);
    invoke("download", { id: fit!.id }).catch((e) => (setGetting(false), toast(e.message, "error")));
  };
  const lang = language(langName(s.voice.language));
  const heard = downloads.find((d) => d.id === cur), curName = heard?.name ?? tr("The hearing model");
  return (
    <>
      <Group>
        <Setting label={tr("Microphone")}>
          <Select label={tr("Microphone")} value={s.voice.mic ?? "default"} onChange={(v) => put("voice.mic", v === "default" ? null : v)} options={[{ value: "default", label: tr("Windows default") }, ...mics.filter((m) => m.id !== "default").map((m) => ({ value: m.id, label: m.name }))]} width={210} />
        </Setting>
        <Setting label={tr("Talk key works by")} help={s.voice.mode === "hold" ? tr("Hold the key while you speak.") : s.voice.mode === "toggle" ? tr("Press once to start, once to stop.") : tr("Tap once and talk freely. Tap again to stop.")}>
          <Segmented
            label={tr("Talk mode")}
            size="sm"
            value={s.voice.mode}
            onChange={(v) => put("voice.mode", v)}
            options={[
              { value: "hands_free", label: tr("Talk freely") },
              { value: "toggle", label: tr("One request") },
              { value: "hold", label: tr("Hold to talk") },
            ]}
          />
        </Setting>
        <Setting label={tr("Live voice")} help={s.voice.live ? tr("The talk key opens a live call with a cloud AI and ends it. Talk over it to cut in. It costs money, counted like other cloud AIs. New, not yet tried with a real account.") : tr("Off: the voice on this PC hears and speaks. A live call with OpenAI or Gemini needs its key in Connections. New, not yet tried with a real account.")}>
          <Select label={tr("Live voice")} value={s.voice.live} onChange={(v) => put("voice.live", v)} options={[{ value: "", label: tr("Off") }, { value: "openai-live", label: "OpenAI" }, { value: "gemini-live", label: "Gemini" }]} width={210} />
        </Setting>
        <Setting label={tr("Language")} help={heard && (heard.languages.some((l) => MANY.includes(l)) ? tr("{name} hears many languages.", { name: heard.name }) : tr("{name} hears {langs}.", { name: heard.name, langs: listed(heard.languages.map(language)) }))}>
          <Select
            label={tr("Language")}
            value={s.voice.language}
            onChange={(v) => put("voice.language", v)}
            options={[{ value: "auto", label: tr("Detect") }, ...LANGS.map(([value, name]) => ({ value, label: language(name) }))]}
          />
        </Setting>
        {fit && (
          <Setting label={tr("{name} does not hear {lang}.", { name: curName, lang })} stack>
            <div>
              <Button size="sm" disabled={coming} onClick={getFit}>
                {coming ? (fitDl?.total ? tr("Getting it, {pct}", { pct: pct(fitDl.done / fitDl.total) }) : tr("Getting it")) : (fitDl?.status === "ready" ? tr("Use the one that hears {lang}", { lang }) : tr("Get the one that hears {lang}", { lang }))}
              </Button>
              {fitDl?.status === "failed" && <FailNote dl={fitDl} id={fit.id} />}
            </div>
          </Setting>
        )}
        {WAKE && <Setting label={tr("Wake word")} help={tr("Say “Hey Space Command”, then your request. Listening for the phrase stays on this PC.")} stack={!!(s.voice.wake_word && dl && dl.status !== "ready")}>
          <div>
            <Switch
              label={tr("Wake word")}
              on={s.voice.wake_word}
              onChange={(v) => {
                put("voice.wake_word", v);
                if (v && dl?.status !== "ready") getWake();
              }}
            />
          </div>
          {s.voice.wake_word && dl && dl.status !== "ready" && (
            <div className="store-prog">
              {dl.status === "failed" ? <FailNote dl={dl} id={WAKE.id} /> : <Progress value={dl.status === "installing" || !dl.total ? null : dl.done / dl.total} label={tr("Downloading {name}", { name: WAKE.name })} />}
              <span className="faint small">{dl.status === "failed" ? <Button size="sm" onClick={getWake}>{tr("Try again")}</Button> : dl.status === "installing" ? tr("Checking and installing") : !dl.total ? tr("Starting") : pct(dl.done / dl.total)}</span>
            </div>
          )}
        </Setting>}
        {WAKE && <Setting label={tr("Wake phrases")} help={tr("Phrases that start listening, separated by commas.")} stack>
          <Field label={tr("Wake phrases")} hideLabel value={phrases} onChange={setPhrases} placeholder={tr("Hey Space Command, Hey Space")} />
          <div>
            <Button size="sm" disabled={phrases === s.voice.wake_phrases.join(", ")} onClick={() => put("voice.wake_phrases", phrases.split(",").map((p) => p.trim()).filter(Boolean))}>
              {tr("Save")}
            </Button>
          </div>
        </Setting>}
      </Group>
      <Group title={tr("Dictation")} note={tr('Dictation: click into any text box and say "take dictation". Say "stop dictation" to end.')}>
        <Setting label={tr("Keep every word")} help={tr("Also writes um, uh and words said twice.")}>
          <Switch label={tr("Keep every word")} on={s.voice.keep_every_word} onChange={(v) => put("voice.keep_every_word", v)} />
        </Setting>
      </Group>
      <Group title={tr("Speaking")}>
        <Setting label={tr("Answer aloud when I speak")}>
          <Switch label={tr("Answer aloud when I speak")} on={s.voice.speak_replies} onChange={(v) => put("voice.speak_replies", v)} />
        </Setting>
        <Setting label={tr("Also when I type")}>
          <Switch label={tr("Answer aloud when I type")} on={s.voice.speak_replies && s.voice.speak_typed} disabled={!s.voice.speak_replies} onChange={(v) => put("voice.speak_typed", v)} />
        </Setting>
        <Setting label={tr("Speed")}>
          <Slider label={tr("Voice speed")} min={0.7} max={1.5} step={0.05} value={s.voice.speed} onChange={(v) => put("voice.speed", v)} format={(v) => `${num(v, 2)}×`} />
        </Setting>
        <Setting label={tr("Volume")}>
          <Slider label={tr("Voice volume")} min={0} max={1} step={0.05} value={s.voice.volume} onChange={(v) => put("voice.volume", v)} format={pct} />
        </Setting>
        <Setting label={tr("Hear a sample")}>
          <Button size="sm" icon="play" onClick={() => invoke("say", { text: "Hello. This is how I sound." })}>
            {tr("Play")}
          </Button>
        </Setting>
      </Group>
      <More>
      <Group title={tr("Words to know")} note={tr("Names and terms it should spell your way, separated by commas.")}>
        <Setting label={tr("Spelled your way")} stack>
          <Field label={tr("Words to know")} hideLabel value={terms} onChange={setTerms} placeholder={tr("Obsidian, Kokoro, Rahim")} />
          <div>
            <Button size="sm" disabled={terms === s.voice.terms.join(", ")} onClick={() => put("voice.terms", terms.split(",").map((t) => t.trim()).filter(Boolean))}>
              {tr("Save")}
            </Button>
          </div>
        </Setting>
      </Group>
      </More>
    </>
  );
}
