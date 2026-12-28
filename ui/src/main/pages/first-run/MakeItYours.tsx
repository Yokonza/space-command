import { useState } from "react";
import { useApp } from "../../../shared/store";
import { Icon } from "../../../shared/icons";
import { KeyRecorder, talkHelp, Select, Switch } from "../../../shared/ui";
import { profileLine } from "../Home";
import { t as tr } from "../../../lang";

export function Yours() {
  const { app, set } = useApp();
  const k = app.settings.keys;
  const [use, setUse] = useState(() => {
    try {
      return localStorage.getItem("sc.use") ?? "everyday";
    } catch {
      return "everyday";
    }
  });
  const pick = (v: string) => {
    setUse(v);
    try {
      localStorage.setItem("sc.use", v);
    } catch {
      /* storage blocked: choice only changes examples */
    }
  };
  return (
    <div className="fr-wide narrow">
      <h1 className="fr-h">{tr("Make it yours")}</h1>
      <div className="fr-sw">
        <div>
          <strong>{tr("Talk")}</strong>
          <span className="faint">{talkHelp(app.settings.voice.mode)}</span>
        </div>
        <KeyRecorder label={tr("Talk shortcut")} value={k.talk} taken={[k.stop, k.bar, k.pause, k.show]} onChange={(v) => set("keys.talk", v)} />
      </div>
      <div className="fr-sw">
        <div>
          <strong>{tr("Stop")}</strong>
          <span className="faint">{tr("Stops everything at once.")}</span>
        </div>
        <KeyRecorder label={tr("Stop shortcut")} value={k.stop} taken={[k.talk, k.bar, k.pause, k.show]} onChange={(v) => set("keys.stop", v)} />
      </div>
      <div className="fr-sw">
        <div>
          <strong>{tr("Start with Windows")}</strong>
          <span className="faint">{tr("Waits in the tray. Not listening.")}</span>
        </div>
        <Switch label={tr("Start with Windows")} on={app.settings.general.start_with_windows} onChange={(v) => set("general.start_with_windows", v)} />
      </div>
      <div className="fr-sw">
        <div>
          <strong>{tr("Mode")}</strong>
          <span className="faint">{tr("Act does the work. Guide points, you click.")}</span>
        </div>
        <Select
          label={tr("Mode")}
          value={app.settings.control.mode}
          onChange={(v) => set("control.mode", v)}
          options={[
            { value: "act", label: tr("Act") },
            { value: "guide", label: tr("Guide") },
            { value: "ask", label: tr("Ask") },
          ]}
        />
      </div>
      <div className="fr-sw">
        <div>
          <strong>{tr("What will you use it for most?")}</strong>
          <span className="faint">{tr("This only changes the examples you see.")}</span>
        </div>
        <Select
          label={tr("Main use")}
          value={use}
          onChange={pick}
          options={[
            { value: "everyday", label: tr("Everyday help") },
            { value: "guide", label: tr("Show me how") },
            { value: "coding", label: tr("Coding") },
          ]}
        />
      </div>
      <div className="fr-summary">
        <Icon name="shield" size={18} />
        <span>{profileLine(app.roles, app.settings.privacy.send_screen)}</span>
      </div>
    </div>
  );
}
