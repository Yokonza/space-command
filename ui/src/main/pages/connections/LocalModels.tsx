import { useState } from "react";
import { invoke, type Found } from "../../../shared/api";
import { Browse, Button, Pill, useToast } from "../../../shared/ui";
import { downloads } from "../../catalog";
import { mb } from "./common";
import { said, t as tr } from "../../../lang";

/** The app names models by catalog id; the person reads the names this page shows. Longest ids first, so none is
 *  cut inside another. */
const named = (text: string) =>
  [...downloads].sort((a, b) => b.id.length - a.id.length).reduce((t, d) => t.replaceAll(d.id, d.name), text);

/** "Add your own model": a folder the person chooses is looked through (GGUF files, an Ollama or LM Studio folder,
 *  Whisper, Piper and sherpa-onnx voices) and each find gets Use, or says in one sentence why it cannot work. Nothing
 *  is copied or changed; Space Command runs a brain model itself. `kind` shows the finds for this tab. */
export function AddOwnModel({ kind }: { kind: "model" | "voice" }) {
  const toast = useToast();
  const [found, setFound] = useState<Found[] | null>(null);
  const [told, setSaid] = useState<{ ok: boolean; text: string } | null>(null);
  const mine = (found ?? []).filter((f) => (kind === "model") === (f.kind === "brain"));
  const look = (folder: string) =>
    invoke("scan_models", { folder }).then(
      (f) => (setFound(f), setSaid(null)),
      (e) => toast((e as Error).message, "error"),
    );
  const use = (f: Found) => {
    if (f.kind !== "brain") setSaid({ ok: true, text: tr("Trying {name} here first. This takes a few seconds.", { name: f.name }) });
    return invoke("use_found", { found: f }).then(
      (t) => setSaid({ ok: true, text: named(t) }),
      (e) => setSaid({ ok: false, text: named((e as Error).message) }),
    );
  };
  return (
    <section className="store own" aria-label={tr("Add your own model")}>
      <div className="srow">
        <div className="srow-main">
          <div className="srow-t">{tr("Add your own model")}</div>
          <div className="srow-m faint">
            {kind === "model" ? tr("A model you already have: Space Command runs it for you.") : tr("A voice model you already have.")} {tr("Nothing is copied or changed.")}
          </div>
        </div>
        <div className="store-act">
          <Browse label={tr("Choose a folder")} onPick={look} />
        </div>
      </div>
      {found && !mine.length && <p className="cs-msg">{kind === "model" ? tr("No thinking models in that folder.") : tr("No voice models in that folder.")}</p>}
      {mine.map((f) => (
        <div key={f.path} className="srow">
          <div className="srow-main">
            <div className="srow-t">
              {f.name} <Pill>{f.source}</Pill>
            </div>
            <div className="srow-m faint">
              {[f.size ? mb(Math.round(f.size / 1048576)) : "", f.context ? tr("remembers {n}k words", { n: Math.round(f.context / 1024) }) : "", f.kind === "brain" ? (f.mmproj ? tr("sees pictures") : tr("text only")) : f.kind === "hear" ? tr("hears you") : tr("speaks")]
                .filter(Boolean)
                .join(" · ")}
            </div>
            {f.why && <div className="srow-m">{said(f.why)}</div>}
          </div>
          <div className="store-act">
            <Button size="sm" kind="primary" disabled={!!f.why} aria-label={tr("Use {name}", { name: f.name })} onClick={() => use(f)}>
              {tr("Use")}
            </Button>
          </div>
        </div>
      ))}
      {told && (
        <p role="status" className={`cs-msg ${told.ok ? "ok" : "bad"}`}>
          {said(told.text)}
        </p>
      )}
    </section>
  );
}
