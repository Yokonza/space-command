import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import { invoke } from "../../shared/api";
import { themeOf, useApp, useSpring } from "../../shared/store";
import { Button, pretty, useToast } from "../../shared/ui";
import { useHardware } from "./Connections";
import { stage as sky } from "../horizon/stage";
import { point } from "../horizon/course";
import "./pages.css";
// The leaving step reads the new direction through `custom`, so Back slides the other way.
import { TryIt } from "./first-run/TryIt";
import { Access } from "./first-run/Access";
import { ChooseAI, localBrain, tooHeavy } from "./first-run/ChooseAI";
import { VoiceStep, isLight, isSlow, voiceFor } from "./first-run/Voice";
import { Yours } from "./first-run/MakeItYours";
import { downloads } from "../catalog";
import { pct, size, t } from "../../lang";
export { isLight, VOICE, voicePicks } from "./first-run/Voice";
export { localBrain } from "./first-run/ChooseAI";

const slide = {
  in: (d: number) => ({ opacity: 0, x: d * 32 }),
  out: (d: number) => ({ opacity: 0, x: d * -24, transition: { duration: 0.14 } }),
};

const STEPS = ["Try it", "Access", "Choose an AI", "Voice", "Make it yours"]; // shown through t()

/** What downloads behind the steps, in one line above the buttons. One that failed can be tried again from any step;
 *  `own`: the page says so itself. `name`: what the big button would download, as its row can be under the edge. */
function Coming({ own, name }: { own: boolean; name?: string }) {
  const { app } = useApp();
  const toast = useToast();
  const its = (...status: string[]) => downloads.filter((d) => status.includes(app.downloads[d.id]?.status));
  const names = (l: typeof downloads) => l.map((d) => d.name).join(", ");
  const on = its("downloading", "installing"), failed = own ? [] : its("failed");
  const sum = (k: "done" | "total") => on.reduce((n, d) => n + app.downloads[d.id][k], 0);
  if (on.length)
    return (
      <p className="fr-coming faint small">
        {t("Downloading {name}", { name: names(on) })}
        {!!sum("total") && ` · ${pct(sum("done") / sum("total"))}`}
      </p>
    );
  if (!failed.length) return name ? <p className="fr-coming faint small">{`${name} · ${t("Best for this PC")}`}</p> : null;
  return (
    <div className="fr-coming small" role="status">
      <span>
        {t("Download failed.")} {names(failed)}
      </span>
      <Button size="sm" onClick={() => failed.forEach((d) => invoke("download", { id: d.id }).catch((e) => toast(e.message, "error")))}>
        {t("Retry")}
      </Button>
    </div>
  );
}

export default function FirstRun() {
  const { app, set } = useApp();
  const toast = useToast();
  const [step, setStep] = useState(0);
  const [dir, setDir] = useState(1);
  const [way, setWay] = useState("local"); // the card chosen in the AI step
  const sheet = useSpring("sheet");
  const hw = useHardware();
  const ram = hw?.ram_mb ?? 0;
  const light = isLight(app.settings.general.light, ram);
  const slow = isSlow(hw?.threads);
  const local = localBrain(ram, light, hw?.vram_mb ?? 0);
  const dl = local && app.downloads[local.id];
  // Keep watching after the download step unmounts, so Continue cannot leave the user with no AI.
  useEffect(() => {
    if (local && dl?.status === "ready" && !app.roles.brain) invoke("choose", { role: "brain", id: local.id }).catch((e) => toast(e.message, "error"));
  }, [dl?.status]); // eslint-disable-line react-hooks/exhaustive-deps
  // Each step opens at its top, not where the last one was scrolled to.
  const stage = useRef<HTMLDivElement>(null);
  useEffect(() => {
    stage.current?.scrollTo({ top: 0 });
  }, [step]);
  // The setup is a flight of its own: a stop for each step, and more light at each stop.
  const box = useRef<HTMLDivElement>(null);
  const [[W, H], setSize] = useState([0, 0]);
  useLayoutEffect(() => {
    const read = () => setSize([box.current!.clientWidth, box.current!.clientHeight]);
    const seen = new ResizeObserver(read);
    seen.observe(box.current!);
    read();
    return () => seen.disconnect();
  }, []);
  const low = H < 620, ship = low ? 46 : 92, peak = low ? 46 : 92, end = peak + (low ? 6 : 26);
  const rtl = document.documentElement.dir === "rtl", at = (k: number) => W * (rtl ? 1 - k : k);
  const [from, to] = low ? [0.28, 0.72] : [0.1, 0.9]; // in a low window the way fits between "Set up later" and the window buttons
  const w = { a: [at(from), end], c: [at((from + to) / 2), 2 * peak - end], b: [at(to), end] } as { a: [number, number]; c: [number, number]; b: [number, number] };
  const stop = (i: number) => point(w, i / (STEPS.length - 1));
  const theme = themeOf(app.settings);
  useEffect(() => sky.setTheme(theme, 0.4 + 0.15 * step), [theme, step]);
  useEffect(() => {
    if (!W) return;
    const [x, y] = stop(step);
    sky.view(step * 0.2 * (rtl ? -1 : 1), 0.05, 1.9);
    sky.place(x, y - ship * 0.46, ship, 20);
  }, [W, H, step]); // eslint-disable-line react-hooks/exhaustive-deps
  const go = (n: number) => {
    setDir(n > step ? 1 : -1);
    setStep(n);
  };
  const finish = () => set("first_run", false);
  // What the page recommends and this PC does not have yet. The big button gets it, and setup goes on meanwhile.
  const heavy = tooHeavy(light || slow, hw?.vram_mb);
  const want = step === 2 && way === "local" && !heavy && !app.roles.brain ? [local.id] : step === 3 && !app.roles.hear ? voiceFor(light || ram === 0, slow) : [];
  const get = want.filter((id) => !app.downloads[id] || app.downloads[id].status === "failed");
  const mb = get.reduce((n, id) => n + (downloads.find((d) => d.id === id)?.size_mb ?? 0), 0);
  const next = () => {
    get.forEach((id) => invoke("download", { id }).catch((e) => toast(e.message, "error")));
    go(step + 1);
  };

  return (
    <motion.div className="fr" ref={box} role="dialog" aria-modal="true" aria-label={t("Set up Space Command")} initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0, scale: 1.01, transition: { duration: 0.22 } }}>
      <svg className="fr-way" width={W} height={H} aria-hidden="true">
        <path d={`M${w.a}Q${w.c} ${w.b}`} className="course" />
        <motion.path d={`M${w.a}Q${w.c} ${w.b}`} className="trail" initial={false} animate={{ pathLength: step / (STEPS.length - 1), pathSpacing: 2 }} transition={{ duration: 0.9, ease: [0.3, 0, 0.2, 1] }} />
        {STEPS.map((s, i) => {
          const [cx, cy] = stop(i);
          return <circle key={s} cx={cx} cy={cy} r={i > step ? 3 : 5} className={`way ${i > step ? "next" : i === step ? "run" : ""}`} />;
        })}
      </svg>
      <div className="fr-top">
        <ol className="fr-steps" aria-label={t("Steps")}>
          {STEPS.map((s, i) => (
            <li key={s} aria-current={i === step ? "step" : undefined} className={i === step ? "on" : ""} style={{ left: stop(i)[0], top: stop(i)[1] + 12 }}>
              {t(s)}
              {i < step && <span className="sr-only">, {t("Done")}</span>}
            </li>
          ))}
        </ol>
        <Button kind="ghost" size="sm" onClick={finish}>
          {t("Set up later")}
        </Button>
      </div>
      <div className="fr-pane glass" style={{ marginTop: end + (low ? 32 : 54) }}>
      <div className="fr-stage" ref={stage}>
        <AnimatePresence mode="wait" custom={dir} initial={false}>
          <motion.div key={step} className="fr-step" custom={dir} variants={slide} initial="in" animate={{ opacity: 1, x: 0, transition: sheet }} exit="out">
            {step === 0 && <TryIt />}
            {step === 1 && <Access />}
            {step === 2 && <ChooseAI local={local} light={light || slow} heavy={heavy} onWay={setWay} />}
            {step === 3 && <VoiceStep light={light || ram === 0} slow={slow} />}
            {step === 4 && <Yours />}
          </motion.div>
        </AnimatePresence>
      </div>
      <Coming own={step === 2 || step === 3} name={step === 2 && get.length ? local.name : undefined} />
      <div className={`fr-foot${step === 3 || step === 4 ? " narrow" : ""}`}>
        <AnimatePresence>
          {step > 0 && (
            <motion.div initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }}>
              <Button kind="ghost" icon="chevronLeft" onClick={() => go(step - 1)}>
                {t("Back")}
              </Button>
            </motion.div>
          )}
        </AnimatePresence>
        <span className="grow" />
        {(step === 2 || step === 3) && (
          <Button kind="ghost" onClick={() => go(step + 1)}>
            {t("Skip")}
          </Button>
        )}
        {step < 4 ? (
          <Button kind="primary" size="lg" icon={get.length ? "download" : undefined} onClick={next} data-autofocus>
            {get.length ? `${t("Download")} · ${size(mb)}` : t("Continue")}
          </Button>
        ) : (
          <>
            <Button
              size="lg"
              onClick={async () => {
                await invoke("hide_character", { on: false });
                toast(app.roles.hear ? t("Press {keys} anywhere and say: open YouTube.", { keys: pretty(app.settings.keys.talk) }) : t("Press {keys} anywhere and type: open YouTube.", { keys: pretty(app.settings.keys.bar) }), "ok");
                finish();
              }}
            >
              {t("Try on desktop")}
            </Button>
            <Button kind="primary" size="lg" onClick={finish} data-autofocus>
              {t("Open workspace")}
            </Button>
          </>
        )}
      </div>
      </div>
    </motion.div>
  );
}
