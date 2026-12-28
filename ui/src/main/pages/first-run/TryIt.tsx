import { useEffect, useRef, useState } from "react";
import { invoke, listen, type Events } from "../../../shared/api";
import { Icon } from "../../../shared/icons";
import { Button, Em, useToast } from "../../../shared/ui";
import { useLive } from "../../live";
import { said, t } from "../../../lang";

/** The first page: a real order the normal way, without an AI or a download, and a real Undo. The answer shown is
 *  the app's own, also when it did not work; setup goes on either way. */
export function TryIt() {
  const toast = useToast();
  const live = useLive();
  const [order, setOrder] = useState("Open Calculator");
  useEffect(() => void invoke("first_order").then(setOrder, () => {}), []);
  const [offer, setOffer] = useState<Events["undo"]>(null);
  useEffect(() => listen("undo", setOffer), []);
  const [busy, setBusy] = useState(false);
  // What was there before the press is not its answer.
  const before = useRef({ reply: live.reply, task: live.tasks[0]?.id });
  const [asked, setAsked] = useState(false);
  const task = asked && live.tasks[0]?.id !== before.current.task ? live.tasks[0] : undefined;
  const reply = asked && live.reply !== before.current.reply ? live.reply?.text : "";
  const run = (act: () => Promise<unknown>) => {
    before.current = { reply: live.reply, task: live.tasks[0]?.id };
    setAsked(true);
    setOffer(null);
    setBusy(true);
    act().catch((e) => toast((e as Error).message, "error")).finally(() => setBusy(false));
  };
  const working = busy || task?.status === "running";
  return (
    <div className="fr-center">
      <h1 className="fr-h">
        <Em s={t("Hello. *Try it* first.")} />
      </h1>
      <p className="sub">{t("No account, AI or download needed. It really happens, and you can take it back.")}</p>
      <div className="fr-try">
        <div className="fr-sw">
          <div>
            <strong>{order === "Open Notepad" ? t("Open Notepad") : t("Open Calculator")}</strong>
            <span className="faint">{t("You can say it or type it. Here one press is enough.")}</span>
          </div>
          {offer && (
            <Button icon="undo" disabled={working} onClick={() => run(() => invoke("undo_offered", offer))}>
              {t("Undo")}
            </Button>
          )}
          <Button kind={asked ? "secondary" : "primary"} icon="send" busy={working} disabled={working} onClick={() => run(() => invoke("ask", { text: order }))}>
            {asked ? t("Again") : t("Do it")}
          </Button>
        </div>
        <p className="fr-heard" aria-live="polite">
          {task?.status === "done" && <Icon name="check" size={14} />} {reply || (task && said(task.detail))}
        </p>
      </div>
      <p className="faint small">{t("Your Stop key ends anything at once. If you move the mouse while it works, it steps back and waits for you.")}</p>
    </div>
  );
}
