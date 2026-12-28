import { Sheet } from "../shared/ui";
import { Icon } from "../shared/icons";
import { ORDERS } from "../shared/say";
import { lang, t } from "../lang";

/** "What can I say?": tap an order to run it; orders marked with the keyboard go to the box to change first. */
export function SaySheet({ open, onClose, onTry }: { open: boolean; onClose: () => void; onTry: (say: string, edit: boolean) => void }) {
  return (
    <Sheet open={open} onClose={onClose} title={t("What can I say?")} width="min(620px, 100cqw - 48px)">
      <div className="sheet-body">
      <p className="sub say-sub">{t("Say it with your talk key or type it. Tap one to try it now.")}</p>
      {ORDERS.map((g) => (
        <section key={g.kind} className="say-g" aria-label={t(g.kind)}>
          <h3 className="say-h">{t(g.kind)}</h3>
          <div className="chips">
            {g.orders.map((o) => (
              <button key={o.say} className="chip" aria-label={o.edit ? t("Write: {name}", { name: o.say }) : t("Try: {name}", { name: o.say })} onClick={() => (onTry(o.say, !!o.edit), onClose())}>
                <Icon name={o.edit ? "keyboard" : "play"} size={12} />
                {o.say}
                {lang() !== "en" && <small className="faint">{t(o.say)}</small>}
              </button>
            ))}
          </div>
        </section>
      ))}
      <p className="faint small say-foot">
        <Icon name="keyboard" size={12} /> {t("puts it in the box so you can change the name first.")}
      </p>
      <p className="faint small say-foot">{t('Dictation: click into any text box and say "take dictation". Say "stop dictation" to end.')}</p>
      <p className="faint small say-foot">{t("Marked text: mark some text in any program, then say how to change it.")}</p>
      <p className="faint small say-foot">
        {t("Live voice: talk with OpenAI or Gemini and cut in any time. Choose it in Settings, Voice. New, not yet tried with a real account.")}
      </p>
      </div>
    </Sheet>
  );
}
