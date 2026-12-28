import { useEffect, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import { invoke, type Note } from "../../shared/api";
import { useApp, useDates, useKept } from "../../shared/store";
import { Browse, Button, Empty, Field, Loading, Search, Tip, useLater, useToast } from "../../shared/ui";
import { Icon } from "../../shared/icons";
import { Page } from "../horizon/Page";
import "./pages.css";
import { said, t as tr } from "../../lang";

export default function Memory() {
  const { app, set } = useApp();
  const dt = useDates();
  const toast = useToast();
  const [q, setQ] = useState("");
  const [all, setNotes] = useState<Note[] | null>(null);
  const [failed, setFailed] = useState("");
  const [gone, setGone] = useState<string[]>([]); // forgotten, waiting out the Undo time
  const notes = all?.filter((n) => !gone.includes(n.id)) ?? null;
  const later = useLater();
  const [draft, setDraft] = useKept("sc.memory.draft");
  const [vault, setVault] = useState(app.settings.memory.vault ?? "");
  const choose = (f: string) => set("memory.vault", f.trim() || null).then(() => toast(tr("Vault saved."), "ok"), (e) => toast(e.message, "error"));

  const load = (query: string) => invoke("memory_list", { query }).then((n) => (setNotes(n), setFailed("")), (e) => setFailed(e.message));
  useEffect(() => {
    const t = setTimeout(() => load(q), 120);
    return () => clearTimeout(t);
  }, [q]);

  const save = async () => {
    if (!draft.trim()) return;
    try {
      await invoke("memory_save", { note: draft.trim() });
    } catch (e) {
      return toast((e as Error).message, "error");
    }
    setDraft("");
    toast(tr("Saved to memory."), "ok");
    load(q);
  };

  return (
    <Page title={tr("Memory")} sub={tr("What it knows about you and your work. Every fact shows where it came from.")} tools={<Search value={q} onChange={setQ} label={tr("Search memory")} placeholder={tr("Search memory")} />}>
      <div className="mem-grid">
        <div>
          {failed ? (
            <Empty title={tr("Could not load memory")} text={said(failed)} action={<Button onClick={() => load(q)}>{tr("Try again")}</Button>} />
          ) : !notes ? (
            <Loading text={tr("Loading")} />
          ) : !notes.length ? (
            <Empty title={q ? tr("Nothing matches") : tr("Nothing saved yet")} text={q ? tr("Try fewer words.") : tr("Tell it something to remember, or choose an Obsidian vault.")} />
          ) : (
            <ul className="notes">
              <AnimatePresence initial={false}>
                {notes?.map((n) => (
                  <motion.li key={n.id} layout initial={{ opacity: 0, y: 6 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, scale: 0.98, transition: { duration: 0.15 } }} className="note">
                    <p>{n.text}</p>
                    <div className="note-m">
                      <span className="note-src">
                        <Icon name="folder" size={15} />
                        {said(n.source)}
                        {n.heading && ` › ${n.heading}`}
                      </span>
                      {n.scope && <span className="faint">{n.scope === "you" ? tr("About you") : n.scope === "this project" ? tr("For this project") : tr("For this task")}</span>}
                      <span className="faint">{dt.date(n.date)}</span>
                      <Tip text={tr("Forget this")}>
                        <Button
                          kind="ghost"
                          size="sm"
                          icon="trash"
                          aria-label={tr("Forget this note")}
                          onClick={() => {
                            setGone((g) => [...g, n.id]);
                            later(tr("Forgot the note."), () => invoke("memory_delete", { id: n.id }), () => setGone((g) => g.filter((x) => x !== n.id)));
                          }}
                        />
                      </Tip>
                    </div>
                  </motion.li>
                ))}
              </AnimatePresence>
            </ul>
          )}
        </div>

        <aside className="mem-side">
          <section>
            <h2 className="h2">{tr("Remember")}</h2>
            <Field label={tr("New note")} hideLabel multiline placeholder={tr("For example: I prefer short answers.")} value={draft} onChange={setDraft} onEnter={save} />
            <Button kind="primary" size="sm" disabled={!draft.trim()} onClick={save} className="mt">
              {tr("Save")}
            </Button>
          </section>
          <section>
            <h2 className="h2">{tr("Obsidian vault")}</h2>
            <p className="muted small">{tr("Notes stay plain Markdown in your vault. It writes only inside it and never overwrites a change made in another app.")}</p>
            <Field label={tr("Vault folder")} placeholder={"C:\\Users\\you\\Notes"} value={vault} onChange={setVault} help={app.settings.memory.vault ? tr("In use.") : tr("Without a vault, notes stay in the app folder on this PC.")} />
            <div className="add-row mt">
              <Browse start={vault} onPick={(f) => (setVault(f), choose(f))} />
              <Button size="sm" disabled={vault.trim() === (app.settings.memory.vault ?? "")} onClick={() => choose(vault)}>
                {tr("Use this folder")}
              </Button>
            </div>
          </section>
        </aside>
      </div>
    </Page>
  );
}
