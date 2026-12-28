import { useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import { invoke, type Settings as S } from "../../../shared/api";
import { Icon } from "../../../shared/icons";
import { Button, Group, Segmented, Select, Setting, Slider, Switch } from "../../../shared/ui";
import character from "../../../assets/logo-06.png";
import { fontWeights, nearestWeight } from "../../../shared/fonts";
import { inkFor, letters } from "../../../overlay/captions";
import { useS } from "./common";
import { BASE_FONTS, COLOUR, useAddedFonts } from "./Look";
import { num, t } from "../../../lang";

export function Character() {
  const { s, put, app } = useS();
  const o = s.overlay;
  const ws = fontWeights(o.font);
  const weight = nearestWeight(o.font, o.weight);
  const [replay, setReplay] = useState(0);
  const added = useAddedFonts();
  return (
    <>
      <Preview o={o} replay={replay} />
      <div className="prev-bar">
        <Button size="sm" kind="ghost" icon="play" onClick={() => setReplay((r) => r + 1)}>
          {t("Play again")}
        </Button>
      </div>
      <Group title={t("Replies on screen")}>
        <Setting label={t("Show replies")} help={t("Off keeps only the character.")}>
          <Switch label={t("Show replies")} on={o.replies} onChange={(v) => put("overlay.replies", v)} />
        </Setting>
        <Setting label={t("Background")}>
          <Segmented
            label={t("Background")}
            size="sm"
            value={o.background}
            onChange={(v) => put("overlay.background", v)}
            options={[
              { value: "none", label: t("None") },
              { value: "glass", label: t("Glass") },
              { value: "dark", label: t("Dark") },
            ]}
          />
        </Setting>
        <Setting label={t("Font")} help={t("Fonts you add under Look appear here too.")}>
          <Select label={t("Caption font")} value={o.font} onChange={(v) => put("overlay.font", v)} options={[...new Set([...BASE_FONTS, ...added, s.look.font, o.font])].map((f) => ({ value: f, label: f }))} width={190} />
        </Setting>
        <Setting label={t("Text size")}>
          <Slider label={t("Caption text size")} min={16} max={40} value={o.text_size} onChange={(v) => put("overlay.text_size", v)} format={(v) => `${num(v)} px`} />
        </Setting>
        <Setting label={t("Weight ~ of the letters")} help={ws.length > 1 ? undefined : t("{font} comes in one weight.", { font: o.font })}>
          {ws.length > 1 && <Slider label={t("Caption weight")} min={0} max={ws.length - 1} value={ws.indexOf(weight)} onChange={(i) => put("overlay.weight", ws[i])} format={(i) => num(ws[i])} />}
        </Setting>
        <Setting label={t("Colour")}>
          <Segmented
            label={t("Caption colour")}
            size="sm"
            value={o.color}
            onChange={(v) => put("overlay.color", v)}
            options={[
              { value: "auto", label: t("Auto") },
              { value: "light", label: t("Light") },
              { value: "dark", label: t("Dark") },
            ]}
          />
        </Setting>
        <Setting label={t("How words appear")}>
          <Segmented
            label={t("How words appear")}
            size="sm"
            value={o.animation}
            onChange={(v) => (put("overlay.animation", v), setReplay((r) => r + 1))}
            options={[
              { value: "soft", label: t("Soft") },
              { value: "blur", label: t("Blur") },
              { value: "fade", label: t("Fade") },
              { value: "type", label: t("Type ~ letter by letter") },
              { value: "none", label: t("None") },
            ]}
          />
        </Setting>
        <Setting label={t("Lines")}>
          <Slider label={t("Caption lines")} min={1} max={4} value={o.lines} onChange={(v) => put("overlay.lines", v)} />
        </Setting>
      </Group>
      <Group title={t("Character")}>
        <Setting label={t("Size")}>
          <Slider label={t("Character size")} min={44} max={96} step={4} value={o.character_size} onChange={(v) => put("overlay.character_size", v)} format={(v) => `${num(v)} px`} />
        </Setting>
        <Setting label={t("Expression")} help={t("Still keeps the eyes calm. Captions stay either way.")}>
          <Segmented
            label={t("Expression")}
            size="sm"
            value={o.expressive}
            onChange={(v) => put("overlay.expressive", v)}
            options={[
              { value: "full", label: t("Expressive") },
              { value: "gentle", label: t("Subtle") },
              { value: "still", label: t("Still ~ not moving") },
            ]}
          />
        </Setting>
        <Setting label={t("Glow")}>
          <div className="swatches" role="radiogroup" aria-label={t("Glow colour")}>
            {["#7C74FF", "#5CE1C6", "#FFB86B", "#FF7AA8"].map((c) => (
              <motion.button key={c} role="radio" aria-checked={o.glow_color === c} aria-label={t(COLOUR[c])} title={t(COLOUR[c])} className="swatch" style={{ background: c }} whileHover={{ scale: 1.12 }} whileTap={{ scale: 0.92 }} onClick={() => put("overlay.glow_color", c)}>
                {o.glow_color === c && <Icon name="check" size={12} />}
              </motion.button>
            ))}
          </div>
          <Switch label={t("Glow")} on={o.glow} onChange={(v) => put("overlay.glow", v)} />
        </Setting>
        <Setting label={t("Voice lines")} help={t("Lines beside the logo that move with your voice.")}>
          <Switch label={t("Voice lines")} on={o.voice_lines} onChange={(v) => put("overlay.voice_lines", v)} />
        </Setting>
        <Setting label={t("Hide when idle")}>
          <Switch label={t("Hide when idle")} on={o.hide_when_idle} onChange={(v) => put("overlay.hide_when_idle", v)} />
        </Setting>
        <Setting label={t("Character now")} help={app.hidden ? t("Hidden.") : o.hide_when_idle ? t("Shown when it works.") : t("Shown.")}>
          <Button size="sm" onClick={() => invoke("hide_character", { on: !app.hidden })}>
            {app.hidden ? t("Unhide") : t("Hide")}
          </Button>
        </Setting>
      </Group>
    </>
  );
}

const SAMPLE = "Found three design notes. I put the links under Today in your brief."; // shown through t()

function Preview({ o, replay }: { o: S["overlay"]; replay: number }) {
  const words = t(SAMPLE).split(" ");
  // The preview's backdrop is a fixed gradient about this bright, so Auto is shown as it would pick.
  const dark = inkFor(o.color, 0.33, o.background) === "dark";
  const ink = dark ? "#14151c" : "#fff";
  const halo = dark ? "rgba(255,255,255,.55)" : "rgba(0,0,0,.45)";
  return (
    <div className="preview" aria-label={t("Preview of the character and a reply")}>
      <motion.img src={character} alt="" style={{ width: o.character_size, filter: o.glow ? `drop-shadow(0 0 14px ${o.glow_color})` : "none" }} key={`c${replay}`} initial={{ y: -8, scale: 0.88, opacity: 0 }} animate={{ y: 0, scale: [0.88, 1.03, 1], opacity: 1 }} transition={{ duration: 0.32 }} />
      <AnimatePresence>
        {o.replies && (
          <motion.p
            key={`t${replay}${o.animation}`}
            className={`prev-cap bg-${o.background}`}
            style={{ fontFamily: `"${o.font}", Geist, system-ui, sans-serif`, fontSize: o.text_size * 0.72, fontWeight: nearestWeight(o.font, o.weight), color: ink, textShadow: o.background === "none" ? `0 0 3px ${halo}, 0 1px 8px ${halo}` : "none", WebkitLineClamp: o.lines }}
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
          >
            {words.map((w, i) => (
              <motion.span
                key={i}
                initial={o.animation === "none" || o.animation === "soft" ? false : o.animation === "blur" ? { opacity: 0, filter: "blur(5px)", y: 3 } : { opacity: 0 }}
                animate={{ opacity: 1, filter: "blur(0px)", y: 0 }}
                transition={{ duration: o.animation === "type" ? 0.01 : 0.22, delay: o.animation === "type" ? i * 0.06 : Math.min(i * 0.05, 0.45) }}
              >
                {o.animation === "soft"
                  ? letters(w).map((ch, j) => (
                      <motion.span key={j} style={{ display: "inline-block" }} initial={{ opacity: 0, filter: "blur(4px)", y: 2 }} animate={{ opacity: 1, filter: "blur(0px)", y: 0 }} transition={{ duration: 0.18, delay: (words.slice(0, i).join(" ").length + j) * 0.026 }}>
                        {ch}
                      </motion.span>
                    ))
                  : w}{" "}
              </motion.span>
            ))}
          </motion.p>
        )}
      </AnimatePresence>
    </div>
  );
}
