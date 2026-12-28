import { useEffect, useState } from "react";
import { inTauri } from "../../shared/api";
import { Button, Group, Setting, useToast } from "../../shared/ui";
import { said, t } from "../../lang";

/** One scheduled request or reminder, as the app lists it (app/src/schedule.rs). `next` names it for Cancel. */
export interface Sched { what: string; when: string; remind: boolean; repeats: boolean; next: number }
export interface SchedApi { list: () => Promise<Sched[]>; cancel: (it: Sched) => Promise<void>; on: (cb: () => void) => () => void }

async function call<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  const core = await import("@tauri-apps/api/core");
  try {
    return await core.invoke<T>(cmd, args);
  } catch (e) {
    throw new Error(typeof e === "string" ? e : "Something went wrong. Try again.");
  }
}

// Outside the app (browser preview) nothing is scheduled.
const live: SchedApi = {
  list: () => (inTauri ? call<Sched[]>("schedules_list") : Promise.resolve([])),
  cancel: (it) => call("schedule_cancel", { what: it.what, next: it.next }),
  on: (cb) => {
    if (!inTauri) return () => {};
    let off: (() => void) | null = null;
    let dead = false;
    import("@tauri-apps/api/event").then((ev) => ev.listen("schedules", () => cb())).then((u) => (dead ? u() : (off = u)));
    return () => {
      dead = true;
      off?.();
    };
  },
};

/** `brief`: in Work, where it shows only what waits; Settings also says that nothing does, and how to add one. */
export default function Scheduled({ api = live, brief }: { api?: SchedApi; brief?: boolean }) {
  const toast = useToast();
  const [items, setItems] = useState<Sched[] | null>(null);
  const load = () => api.list().then(setItems, (e: Error) => toast(e.message, "error"));
  useEffect(() => {
    load();
    return api.on(load);
  }, [api]);

  if (brief && !items?.length) return null;
  return (
    <Group title={t("Scheduled")} note={brief ? undefined : t('Say or type, for example: "every weekday at 9:00 run Morning setup" or "remind me at 5 to call the shop".')}>
      {items && !items.length && <Setting label={t("Nothing is scheduled.")}>{null}</Setting>}
      {items?.map((it) => (
        <Setting key={`${it.next} ${it.what}`} label={it.what} help={`${it.remind ? t("Reminder") : t("Request")}, ${said(it.when)}`}>
          <Button size="sm" aria-label={t("Cancel {name}", { name: it.what })} onClick={() => api.cancel(it).then(load, (e: Error) => (toast(e.message, "error"), load()))}>
            {t("Cancel")}
          </Button>
        </Setting>
      ))}
    </Group>
  );
}
