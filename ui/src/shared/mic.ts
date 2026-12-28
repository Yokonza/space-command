// One rule for every talk button (bar, Home): it follows Voice > talk mode.
// Hold: talks while pressed. Toggle and hands-free: a press starts, the next press stops.
import type { Settings } from "./api";
import { t } from "../lang";

export type TalkMode = Settings["voice"]["mode"];

/** The new talking state after a press ("down") or release ("up"), or null for no change. */
export function micStep(mode: TalkMode, ev: "down" | "up", on: boolean): boolean | null {
  if (mode !== "hold") return ev === "down" ? !on : null;
  return ev === "down" ? (on ? null : true) : on ? false : null;
}

export const micLabel = (mode: TalkMode, on: boolean) => (mode === "hold" ? t("Hold to talk") : on ? t("Stop talking") : t("Talk"));
