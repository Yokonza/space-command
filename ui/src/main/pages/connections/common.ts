import { type AppState, type Role, type Status } from "../../../shared/api";
import type { Connector } from "../../../catalog/types";
import { t } from "../../../lang";

export const statusInfo: Record<Status, { label: string; tone: "ok" | "warn" | "bad" | "plain" | "accent" }> = {
  ready: { label: "Ready", tone: "ok" },
  // Found on this PC, but no real answer yet: not Ready, and it does not tick setup.
  installed: { label: "Installed, not tried yet", tone: "plain" },
  limited: { label: "Limited", tone: "warn" },
  setup: { label: "Needs setup", tone: "plain" },
  offline: { label: "Offline", tone: "bad" },
  reconnect: { label: "Reconnect", tone: "warn" },
  testing: { label: "Testing", tone: "accent" },
};

export const ROLE_LABEL: Record<Role, string> = { brain: "Think with it", vision: "See with it", hear: "Hear me", speak: "Speak to me", code: "Give it coding work" }; // shown through t()

/** Works by seeing and using the app on screen: nothing to connect. */
export const screenOnly = (c: Connector) => c.fields.length === 0 && c.abilities.some((a) => /through the screen/i.test(a));

// Ids that ever reached Ready, so a failed first connect says "Try again", not Reconnect.
const WORKED = "sc.worked";
export function worked(conns: AppState["connections"]): string[] {
  let seen: string[] = [];
  try {
    seen = JSON.parse(localStorage.getItem(WORKED) ?? "[]");
  } catch {
    /* storage blocked */
  }
  const now = [...new Set([...seen, ...Object.keys(conns).filter((k) => conns[k].status === "ready")])];
  if (now.length !== seen.length) {
    try {
      localStorage.setItem(WORKED, JSON.stringify(now));
    } catch {
      /* storage blocked */
    }
  }
  return now;
}

/** What a thing still needs after it was chosen for a role. */
export function afterUse(role: Role, roles: AppState["roles"]) {
  return role === "vision" && !roles.brain ? t("It can see now, but it cannot answer. A thinking AI is still needed: choose one in AI models.") : null;
}

export { size as mb } from "../../../lang";
