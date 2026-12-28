import { useEffect, useRef, useState } from "react";
import { AnimatePresence, motion, useSpring, useTransform } from "motion/react";
import { importFont, savedFonts, type Settings } from "../../../shared/api";
import { OWN_ACCENT, OWN_FONT, OWN_FONT_NAME, themeOf } from "../../../shared/store";
import { Icon } from "../../../shared/icons";
import { Button, Group, Segmented, Select, Setting, Slider, Switch, useToast } from "../../../shared/ui";
import { useS } from "./common";
import { LANGS, chosen, ofWindows, pct, setLang, t, type Lang } from "../../../lang";

const ACCENTS = [OWN_ACCENT, "#7048E8", "#2F6FEB", "#0E9F8C", "#D9480F", "#C2255C", "#171923"];
export const COLOUR: Record<string, string> = { [OWN_ACCENT]: "The sun of the sky", "#7048E8": "Violet", "#2F6FEB": "Blue", "#0E9F8C": "Teal", "#D9480F": "Orange", "#C2255C": "Pink", "#171923": "Graphite", "#7C74FF": "Violet", "#5CE1C6": "Mint", "#FFB86B": "Amber", "#FF7AA8": "Rose" }; // shown through t()
export const BASE_FONTS = ["Geist", "Instrument Serif", "Outfit", "Segoe UI Variable Text", "Segoe UI", "Arial", "Georgia", "Cascadia Code"];

/** Fonts the person added (saved ones are registered at start). */
export function useAddedFonts() {
  const [added, setAdded] = useState<string[]>([]);
  useEffect(() => {
    let live = true;
    savedFonts().then((f) => live && setAdded(f));
    return () => {
      live = false;
    };
  }, []);
  return added;
}

const DAY = { light: 0.2, purple: 0.5, dark: 0.8 } as const;

/** The theme is the time of day: drag the sun, or pick a word. The sun sets, and comes up again as the moon. */
function DayPicker({ s, put }: { s: Settings; put: (path: string, v: unknown) => void }) {
  const box = useRef<HTMLDivElement>(null), at = DAY[themeOf(s)];
  const u = useSpring(at, { stiffness: 120, damping: 18 });
  useEffect(() => u.set(at), [at]);
  const left = useTransform(u, (v) => `${v * 100}%`), top = useTransform(u, (v) => `${24 + 46 * Math.exp(-(((v - 0.6) / 0.13) ** 2))}%`);
  const disc = useTransform(u, [0.2, 0.52, 0.64, 0.8], ["#fff8e8", "#ffd9a0", "#dfe9ff", "#eef4ff"]);
  const drag = (e: React.PointerEvent) => {
    if (!(e.buttons & 1)) return;
    const r = box.current!.getBoundingClientRect(), v = Math.max(0.06, Math.min(0.94, (e.clientX - r.left) / r.width));
    u.set(v);
    const near = (Object.keys(DAY) as (keyof typeof DAY)[]).reduce((a, b) => (Math.abs(DAY[b] - v) < Math.abs(DAY[a] - v) ? b : a));
    if (near !== s.look.theme) put("look.theme", near);
  };
  return (
    <div className="day-pick" ref={box} onPointerMove={drag} onPointerUp={() => u.set(at)} onPointerLeave={() => u.set(at)}>
      <motion.i style={{ left, top, backgroundColor: disc }} />
      <div className="hill" />
      <Segmented
        label={t("Theme")}
        size="sm"
        value={s.look.theme}
        onChange={(v) => put("look.theme", v)}
        options={[
          { value: "light", label: t("Day") },
          { value: "purple", label: t("Dusk") },
          { value: "dark", label: t("Night") },
          { value: "system", label: t("System") },
        ]}
      />
    </div>
  );
}

export function Look() {
  const { s, put } = useS();
  const toast = useToast();
  const [fonts, setFonts] = useState<string[]>(BASE_FONTS.includes(s.look.font) ? BASE_FONTS : [...BASE_FONTS, s.look.font]);
  const added = useAddedFonts();
  const file = useRef<HTMLInputElement>(null);
  const [own, setOwn] = useState(chosen);
  const canFind = "queryLocalFonts" in window;

  const findFonts = async () => {
    try {
      const list = await (window as unknown as { queryLocalFonts: () => Promise<{ family: string }[]> }).queryLocalFonts();
      setFonts([...new Set([...BASE_FONTS, ...list.map((f) => f.family)])]);
      toast(t("Found {n} font.|Found {n} fonts.", { n: new Set(list.map((f) => f.family)).size }), "ok");
    } catch {
      toast(t("Windows did not give the list of fonts. Open this page again to try once more."), "warn");
    }
  };
  const loadFile = async (f: File) => {
    try {
      const name = await importFont(f);
      setFonts((x) => [...new Set([...x, name])]);
      put("look.font", name);
      toast(t("Added {name}. Captions can use it too.", { name }), "ok");
    } catch (e) {
      toast(e instanceof Error && !(e instanceof DOMException) ? e.message : t("That file is not a font this app can read."), "error");
    }
  };

  return (
    <>
      <DayPicker s={s} put={put} />
      <Group>
        <Setting label={t("Language")} help={t("Of the app itself. What you say or type to it can be in another one: see Voice.")}>
          <Select
            label={t("Language")}
            value={own}
            onChange={(v) => (setOwn(v), setLang(v).catch(() => toast(t("That language could not be loaded. Try again."), "error")))}
            options={[{ value: "", label: t("As Windows: {name}", { name: LANGS[ofWindows()] }) }, ...Object.entries(LANGS).map(([value, label]) => ({ value: value as Lang, label }))]}
            width={210}
          />
        </Setting>
        <Setting label={t("Glass")} help={t("See the sky softly through the panels. Off uses solid colours.")}>
          <Switch label={t("Glass")} on={s.look.glass} onChange={(v) => put("look.glass", v)} />
        </Setting>
        <AnimatePresence initial={false}>
          {s.look.glass && (
            <motion.div initial={{ opacity: 0, height: 0 }} animate={{ opacity: 1, height: "auto" }} exit={{ opacity: 0, height: 0 }} style={{ overflow: "hidden" }}>
              <Setting label={t("Glass strength")}>
                <Slider label={t("Glass strength")} min={0} max={1} step={0.05} value={s.look.glass_strength} onChange={(v) => put("look.glass_strength", v)} format={pct} />
              </Setting>
            </motion.div>
          )}
        </AnimatePresence>
        <Setting label={t("Accent colour")} help={t("Used for buttons and highlights. Dark themes lighten it so text stays readable.")}>
          <div className="swatches" role="radiogroup" aria-label={t("Accent colour")}>
            {ACCENTS.map((c) => (
              <motion.button key={c} role="radio" aria-checked={s.look.accent.toLowerCase() === c.toLowerCase()} aria-label={t(COLOUR[c])} title={t(COLOUR[c])} className="swatch" style={{ background: c === OWN_ACCENT ? "var(--sky-sun)" : c }} whileHover={{ scale: 1.12 }} whileTap={{ scale: 0.92 }} onClick={() => put("look.accent", c)}>
                {s.look.accent.toLowerCase() === c.toLowerCase() && <Icon name="check" size={12} />}
              </motion.button>
            ))}
          </div>
        </Setting>
      </Group>
      <Group title={t("Text")}>
        <Setting label={t("Size")}>
          <Slider label={t("Text size")} min={0.85} max={1.25} step={0.05} value={s.look.scale} onChange={(v) => put("look.scale", v)} format={pct} />
        </Setting>
        <Setting label={t("Spacing")}>
          <Segmented
            label={t("Spacing")}
            size="sm"
            value={s.look.density}
            onChange={(v) => put("look.density", v)}
            options={[
              { value: "cosy", label: t("Cosy") },
              { value: "compact", label: t("Compact") },
            ]}
          />
        </Setting>
        <Setting label={t("Font")} help={canFind ? t("Pick one, find more on this PC, or load a font file.") : t("Pick one or load a font file.")}>
          <Select label={t("Font")} value={s.look.font} onChange={(v) => put("look.font", v)} options={[...new Set([...fonts, ...added])].map((f) => ({ value: f, label: f === OWN_FONT ? OWN_FONT_NAME : f }))} width={190} />
        </Setting>
        <Setting label={t("More fonts")}>
          {canFind && (
            <Button size="sm" onClick={findFonts}>
              {t("Find on this PC")}
            </Button>
          )}
          <Button size="sm" onClick={() => file.current?.click()}>
            {t("Load a file")}
          </Button>
          <input ref={file} type="file" accept=".ttf,.otf,.woff,.woff2" hidden onChange={(e) => e.target.files?.[0] && loadFile(e.target.files[0])} />
        </Setting>
      </Group>
    </>
  );
}
