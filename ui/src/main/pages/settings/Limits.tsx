import { Group, Setting, Slider } from "../../../shared/ui";
import { useS } from "./common";
import { t, usd } from "../../../lang";

export function Limits() {
  const { s, put } = useS();
  return (
    <Group note={t("When a limit is reached, it stops and tells you. Local models cost nothing.")}>
      <Setting label={t("Spend per day")}>
        <Slider label={t("Daily limit")} min={0.5} max={Math.max(20, s.limits.daily_usd)} step={0.5} value={s.limits.daily_usd} onChange={(v) => put("limits.daily_usd", v)} format={(v) => usd(v)} />
      </Setting>
      <Setting label={t("Spend per task")}>
        <Slider label={t("Limit for each task")} min={0.05} max={Math.max(5, s.limits.task_usd)} step={0.05} value={s.limits.task_usd} onChange={(v) => put("limits.task_usd", v)} format={(v) => usd(v)} />
      </Setting>
    </Group>
  );
}
