import { useState } from "react";
import { Button } from "../../../shared/ui";
import { invoke, type CheckLine } from "../../../shared/api";
import mark from "../../../assets/logo-01.png";
import { useS } from "./common";
import { said, t } from "../../../lang";

export function About() {
  const { app, put } = useS();
  // r36p: what `space-command --check` finds, one plain line each; a problem has its one button.
  const [found, setFound] = useState<CheckLine[] | null>(null);
  const [busy, setBusy] = useState(false);
  const check = () => {
    setBusy(true);
    invoke("check_pc")
      .then(setFound)
      .catch((e) => setFound([{ ok: false, line: e.message, button: t("Check again"), action: "again" }]))
      .finally(() => setBusy(false));
  };
  const [report, setReport] = useState("");
  const [writing, setWriting] = useState(false);
  const write = () => {
    setWriting(true);
    invoke("problem_report")
      .then((path) => setReport(t("Your report is ready: {path}. Nothing was sent. Read it before you share it.", { path })))
      .catch((e) => setReport(said(e.message)))
      .finally(() => setWriting(false));
  };
  const act = (f: CheckLine) => (f.action === "again" ? check() : invoke("open_main", { page: f.action! }));
  return (
    <div className="about">
      <img src={mark} alt="Space Command" width={88} height={88} />
      <h4 className="about-t">Space Command</h4>
      <p className="muted">{t("Version {version}. Free and open source.", { version: app.version })}</p>
      <p className="faint small">{t("Fonts: Geologica, Hanken Grotesk, Geist, Instrument Serif and Outfit, under the SIL Open Font Licence.")}</p>
      <Button size="sm" icon="routines" onClick={() => put("first_run", true)}>
        {t("Run setup again")}
      </Button>
      <Button size="sm" disabled={busy} onClick={check}>
        {busy ? t("Checking this PC") : t("Check this PC")}
      </Button>
      <Button size="sm" disabled={writing} onClick={write}>
        {writing ? t("Writing the report") : t("Make a problem report")}
      </Button>
      {report && (
        <p className="small" aria-live="polite">
          {report}
        </p>
      )}
      {found && (
        <ul className="about-check" aria-live="polite">
          {found.map((f) => (
            <li key={f.line} className={f.ok ? "faint small" : "small"}>
              {f.ok ? t("OK.") : t("Problem.")} {f.line.split(/: (.*)/s, 2).map(said).join(": ")}
              {f.button && (
                <>
                  {" "}
                  <Button size="sm" onClick={() => act(f)}>
                    {said(f.button)}
                  </Button>
                </>
              )}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
