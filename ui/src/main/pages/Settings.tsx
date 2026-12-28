import { useEffect, useRef, useState } from "react";
import { motion } from "motion/react";
import { useSpring } from "../../shared/store";
import { Icon, hoverable, type IconName } from "../../shared/icons";
import { Swap, Sheet } from "../../shared/ui";
import "./pages.css";
// The fonts of the caption preview at every weight; the window itself has its own two.
import "@fontsource/geist/300.css";
import "@fontsource/geist/400.css";
import "@fontsource/geist/500.css";
import "@fontsource/geist/600.css";
import "@fontsource/geist/700.css";
import "@fontsource/geist/800.css";
import "@fontsource/outfit/400.css";
import "@fontsource/outfit/500.css";
import "@fontsource/outfit/600.css";
import "@fontsource/outfit/700.css";
import "@fontsource/outfit/800.css";
import "@fontsource/instrument-serif/400.css";
import { General } from "./settings/General";
import { Look } from "./settings/Look";
import { Character } from "./settings/Character";
import { Voice } from "./settings/Voice";
import { Shortcuts } from "./settings/Shortcuts";
import { Control } from "./settings/Control";
import { Privacy } from "./settings/Privacy";
import { Web } from "./settings/Web";
import { Limits } from "./settings/Limits";
import { About } from "./settings/About";
import { t } from "../../lang";
export { AccessChoice, TrustChoice } from "./settings/Control";
export { Folders } from "./settings/Privacy";

export type Section = "general" | "look" | "character" | "voice" | "shortcuts" | "control" | "privacy" | "web" | "limits" | "about";
// Day one first; the rest after a quiet "More" line.
const SECTIONS: { id: Section; label: string; icon: IconName }[] = [
  { id: "general", label: "General", icon: "general" },
  { id: "voice", label: "Voice", icon: "voice" },
  { id: "shortcuts", label: "Shortcuts", icon: "keyboard" },
  { id: "look", label: "Look ~ how the app looks", icon: "look" },
  { id: "privacy", label: "Privacy", icon: "lock" },
  { id: "control", label: "Control and safety", icon: "shield" },
  { id: "character", label: "Character and captions", icon: "character" },
  { id: "web", label: "Web", icon: "globe" },
  { id: "limits", label: "Limits", icon: "limits" },
  { id: "about", label: "About", icon: "about" },
];
const FIRST_MORE: Section = "character";

export default function Settings({ section, onSection }: { section: Section | null; onSection: (s: Section | null) => void }) {
  const [last, setLast] = useState<Section>("general");
  useEffect(() => {
    if (section) setLast(section);
  }, [section]);
  const want = section ?? last, cur = SECTIONS.some((s) => s.id === want) ? want : "general"; // unknown deep link: General
  const glide = useSpring("glide");
  const body = useRef<HTMLDivElement>(null);
  useEffect(() => {
    body.current?.scrollTo({ top: 0 });
  }, [cur]);

  return (
    <Sheet open={!!section} onClose={() => onSection(null)} title={t("Settings")} labelHidden width="min(900px, 100cqw - 48px)" className="settings">
      <div className="set-wrap">
        <nav className="set-nav" aria-label={t("Settings sections")}>
          {SECTIONS.map((s) => [
            s.id === FIRST_MORE && (
              <span key="more" className="set-more" role="separator">
                <span>{t("More")}</span>
              </span>
            ),
            <motion.button key={s.id} className={`nav-i ${cur === s.id ? "on" : ""}`} aria-current={cur === s.id ? "page" : undefined} aria-label={t(s.label)} title={t(s.label)} onClick={() => onSection(s.id)} {...hoverable} whileTap={{ scale: 0.98 }}>
              {cur === s.id && <motion.span layoutId="set-pill" className="nav-pill" transition={glide} />}
              <Icon name={s.icon} size={19} />
              <span className="nav-t">{t(s.label)}</span>
            </motion.button>,
          ])}
        </nav>
        <div className="set-main">
        <h3 className="set-title">{t(SECTIONS.find((s) => s.id === cur)!.label)}</h3>
        <div className="set-body" ref={body}>
          <Swap k={cur}>
              {cur === "general" && <General />}
              {cur === "look" && <Look />}
              {cur === "character" && <Character />}
              {cur === "voice" && <Voice />}
              {cur === "shortcuts" && <Shortcuts />}
              {cur === "control" && <Control />}
              {cur === "privacy" && <Privacy />}
              {cur === "web" && <Web />}
              {cur === "limits" && <Limits />}
              {cur === "about" && <About />}
            </Swap>
        </div>
        </div>
      </div>
    </Sheet>
  );
}
