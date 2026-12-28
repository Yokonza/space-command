import { downloads } from "../../catalog";
import type { AppState } from "../../../shared/api";

/** The languages Settings, Voice offers, with the names the catalog lists. */
export const LANGS: [string, string][] = [["en", "English"], ["bn", "Bangla"], ["hi", "Hindi"], ["es", "Spanish"], ["fr", "French"], ["de", "German"], ["ja", "Japanese"]];
/** The app's own order when no hearing model is chosen (app/src/voice.rs HEAR_ORDER). */
const ORDER = ["moonshine-base-v2", "moonshine-tiny-int8", "parakeet-tdt-0.6b-v3-int8", "sensevoice-small-int8", "whisper-base.en", "whisper-large-v3-turbo-q5_0"];
export const MANY = ["Multilingual", "201 languages and dialects"];

export const langName = (code: string) => LANGS.find((l) => l[0] === code)?.[1] ?? code;

/** The hearing model in use: the chosen one, else the first on this PC in the app's order. */
export const ear = (app: Pick<AppState, "roles" | "downloads">) => app.roles.hear ?? ORDER.find((id) => app.downloads[id]?.status === "ready") ?? null;

/** Whether `id` hears `code`. Online services, no model yet and "Detect": yes. */
export function hears(id: string | null, code: string) {
  const d = downloads.find((x) => x.id === id && x.role === "hear");
  const name = LANGS.find((l) => l[0] === code)?.[1];
  return !d || !name || d.languages.some((l) => MANY.includes(l) || l === name);
}

/** The model to get for `code`: the first on this PC's list that hears it (Parakeet for Europe, SenseVoice for Japanese, Whisper turbo for the rest). */
export const earFor = (code: string) => ORDER.map((id) => downloads.find((d) => d.id === id)!).find((d) => d && hears(d.id, code));
