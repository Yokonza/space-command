// A page rises from behind the horizon: its name stands in the sky, its content on one pane of glass.
import type { ReactNode } from "react";
import { motion } from "motion/react";
import { useMotionLevel, useSpring } from "../../shared/store";
import { Button, Tip } from "../../shared/ui";
import { t } from "../../lang";

export function Page({ title, sub, extra, tools, children }: { title: string; sub: string; extra?: ReactNode; /** Stays while the rest scrolls. */ tools?: ReactNode; children: ReactNode }) {
  const full = useMotionLevel() === "full", rise = useSpring("sheet");
  return (
    <motion.section className="page" initial={full ? { y: "50%", opacity: 0, scale: 0.94 } : { opacity: 0 }} animate={{ y: 0, opacity: 1, scale: 1 }} exit={full ? { y: "30%", opacity: 0, scale: 0.96, transition: { duration: 0.14, ease: [0.5, 0, 0.9, 0.4] } } : { opacity: 0, transition: { duration: 0.08 } }} transition={full ? { type: "spring", stiffness: 210, damping: 27, mass: 0.9 } : rise}>
      <header className="ph">
        <div>
          <h1 className="h1">{title}</h1>
          <p className="sub">{sub}</p>
        </div>
        {extra}
        <div className="ph-x">
          <Tip text={t("Home")}>
            <Button kind="ghost" icon="close" aria-label={t("Close, back to Home")} onClick={() => (location.hash = "home")} />
          </Tip>
        </div>
      </header>
      <div className="pane glass">
        {tools && <div className="bar">{tools}</div>}
        <div className="pane-b">{children}</div>
      </div>
    </motion.section>
  );
}
