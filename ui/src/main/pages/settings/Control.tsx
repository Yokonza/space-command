import { useEffect, useRef, useState } from "react";
import { motion } from "motion/react";
import { invoke, type Commands } from "../../../shared/api";
import { useApp } from "../../../shared/store";
import { Icon, hoverable } from "../../../shared/icons";
import { Button, Field, Group, More, Segmented, Select, Setting, Slider, Switch, useAsk } from "../../../shared/ui";
import { same, useS } from "./common";
import { num, t as tr } from "../../../lang";

const ACCESS = [
  { value: "full", label: "Full access", line: "Does what you ask at once, in any window or part of the screen, even a Buy or Delete you name.", detail: "Asks only before a command it wrote itself, or a payment you did not clearly name.", icon: "apps" },
  { value: "standard", label: "Standard", line: "Opens, reads, clicks and types at once, in the window you name or the one it opens.", detail: "Asks before it sends, deletes or pays without you naming it, and when anything is unclear.", icon: "shield" },
] as const;
type AccessKind = (typeof ACCESS)[number]["value"];

/** Setting `control.access`: both kinds, each with what it does without asking and when it asks. */
export function AccessChoice({ onPick }: { onPick: (v: AccessKind) => void }) {
  const now = useApp().app.settings.control.access;
  return (
    <div className="fr-opts two" role="radiogroup" aria-label={tr("Access")}>
      {ACCESS.map((o) => (
        <motion.button key={o.value} role="radio" aria-checked={now === o.value} className={`fr-opt ${now === o.value ? "on" : ""}`} onClick={() => onPick(o.value)} {...hoverable} whileTap={{ scale: 0.98 }}>
          <Icon name={o.icon} size={20} />
          <strong>{tr(o.label)}</strong>
          <span className="faint">{tr(o.line)}</span>
          <span className="faint">{tr(o.detail)}</span>
        </motion.button>
      ))}
    </div>
  );
}

const TRUST = [
  { value: "serious", label: "Ask before serious things", line: "Works on its own. Asks before sending, deleting, paying or anything unclear that you did not name.", icon: "shield" },
  { value: "each_app", label: "Ask once per app", line: "One yes lets it work in an app until the task ends.", icon: "apps" },
  { value: "always", label: "Ask every time", line: "Asks before every step that changes something.", icon: "lock" },
] as const;

/** Setting `control.trust`. Only a click changes it; Hands enforces it. */
export function TrustChoice({ recommend }: { recommend?: boolean }) {
  const { app, set } = useApp();
  const now = app.settings.control.trust;
  return (
    <div className="fr-opts three" role="radiogroup" aria-label={tr("When to ask you")}>
      {TRUST.map((o) => (
        <motion.button key={o.value} role="radio" aria-checked={now === o.value} className={`fr-opt ${now === o.value ? "on" : ""}`} onClick={() => set("control.trust", o.value)} {...hoverable} whileTap={{ scale: 0.98 }}>
          <Icon name={o.icon} size={20} />
          <strong>
            {tr(o.label)}
            {recommend && o.value === "serious" && ` ${tr("(best)")}`}
          </strong>
          <span className="faint">{tr(o.line)}</span>
        </motion.button>
      ))}
    </div>
  );
}

export function Control() {
  const { s, put } = useS();
  const [asking, ask] = useAsk();
  const chooseAccess = async (value: AccessKind) => {
    if (value === "full" && s.control.access !== "full" && !(await ask(tr("Turn on Full access?"), `${tr(ACCESS[0].line)} ${tr(ACCESS[0].detail)} ${tr("Stop always works, and your blocked apps stay blocked.")}`, tr("Turn on")))) return;
    put("control.access", value);
  };
  return (
    <>
      {asking}
      <Group note={tr("Only you change these: with a click here or in your own words. Never a web page, a job or another agent.")}>
        <Setting label={tr("Access")} stack>
          <AccessChoice onPick={chooseAccess} />
        </Setting>
        <Setting label={tr("Usual mode")}>
          <Segmented
            label={tr("Usual mode")}
            size="sm"
            value={s.control.mode}
            onChange={(v) => put("control.mode", v)}
            options={[
              { value: "ask", label: tr("Ask") },
              { value: "guide", label: tr("Guide") },
              { value: "act", label: tr("Act") },
            ]}
          />
        </Setting>
        {/* Full access replaces this choice (app/src/hands.rs), so it shows only where it counts. */}
        {s.control.access !== "full" && (
          <Setting label={tr("When to ask you")} stack>
            <TrustChoice />
          </Setting>
        )}
        <Setting label={tr("Step back when I move")} help={tr("Pauses at once if you touch the mouse or keyboard while it works.")}>
          <Switch label={tr("Step back when I move")} on={s.control.takeover} onChange={(v) => put("control.takeover", v)} />
        </Setting>
        <Setting label={tr("Keep working when another program moves the mouse")} help={tr("For remote control and macro programs. Your own mouse and keys still pause it, and the Stop key always works.")}>
          <Switch label={tr("Keep working when another program moves the mouse")} on={s.control.others_input} onChange={(v) => put("control.others_input", v)} />
        </Setting>
      </Group>
      <More>
        <Group>
          {/* Full access lifts both limits (app/src/app/ai.rs, limits), so the slider shows only where it counts. */}
          <Setting label={tr("Most steps per task")} help={s.control.access === "full" ? tr("Full access allows {steps} steps and {replies} AI replies.", { steps: num(Math.max(400, s.control.max_steps)), replies: num(Math.max(200, s.control.max_replies)) }) : undefined}>
            {s.control.access !== "full" && <Slider label={tr("Most steps per task")} min={5} max={100} step={5} value={s.control.max_steps} onChange={(v) => put("control.max_steps", v)} />}
          </Setting>
        </Group>
        <NeverTouch />
      </More>
    </>
  );
}

/** SEC-007: each entry says what it covers among the open apps now; adding offers the open apps. */
function NeverTouch() {
  const { s, put } = useS();
  const blocked = s.control.blocked;
  const [add, setAdd] = useState("");
  const [now, setNow] = useState<Commands["never_touch"][1] | null>(null);
  const key = blocked.join("\n");
  useEffect(() => {
    invoke("never_touch").then(setNow, () => setNow(null));
  }, [key]);
  const plus = (v: string) => {
    const t = v.trim();
    if (t && !blocked.some((b) => same(b, t))) put("control.blocked", [...blocked, t]);
    setAdd("");
  };
  const free = now?.open.filter((o) => !blocked.some((b) => same(b, o.program))) ?? [];
  // Hands knows what these two stand for; the list starts empty, so they are offered, never added for the person.
  const suggested = ["Bank", "Password manager"].filter((x) => !blocked.some((b) => same(b, x))); // shown through t()
  const box = useRef<HTMLElement>(null);
  // The removed row's button is gone, so focus moves to the first control left in the list.
  const remove = (b: string) => (put("control.blocked", blocked.filter((x) => x !== b)), requestAnimationFrame(() => box.current?.querySelector<HTMLElement>("button, input")?.focus()));
  return (
    <Group ref={box} title={tr("Never touch")} note={tr("It does not read, click or type in these apps and windows.")}>
      {blocked.map((b) => {
        const covers = now?.covers[b];
        return (
          <Setting key={b} label={b} help={!now ? tr("Looking at open apps") : covers?.length ? tr("Covers: {name}", { name: covers.join(", ") }) : tr("Nothing open now")}>
            <Button size="sm" kind="ghost" icon="close" aria-label={tr("Remove {name}", { name: b })} onClick={() => remove(b)}>
              {tr("Remove")}
            </Button>
          </Setting>
        );
      })}
      {suggested.length > 0 && (
        <Setting label={tr("Suggested")} help={tr("Bank covers bank sites and PayPal.")}>
          {suggested.map((x) => (
            <Button key={x} size="sm" icon="plus" onClick={() => plus(x)}>
              {tr(x)}
            </Button>
          ))}
        </Setting>
      )}
      {free.length > 0 && (
        <Setting label={tr("Add an open app")}>
          <Select label={tr("Add an open app")} value="" onChange={plus} options={[{ value: "", label: tr("Pick one") }, ...free.map((o) => ({ value: o.program, label: o.name, hint: o.program }))]} width={210} />
        </Setting>
      )}
      <div className="add-row">
        <Field label={tr("Add an app or window")} hideLabel placeholder={tr("Program, app or window name")} value={add} onChange={setAdd} onEnter={() => plus(add)} />
        <Button size="sm" icon="plus" disabled={!add.trim()} onClick={() => plus(add)}>
          {tr("Add")}
        </Button>
      </div>
    </Group>
  );
}
