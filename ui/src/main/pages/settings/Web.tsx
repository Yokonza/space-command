import { Group, Setting, Switch } from "../../../shared/ui";
import { useS } from "./common";
import { t } from "../../../lang";

export function Web() {
  const { s, put } = useS();
  return (
    <Group>
      <Setting label={t("Open web pages in our own Edge")} help={t("Reads and uses pages in a separate Edge window in the background. Still being tested, so it is off.")}>
        <Switch label={t("Open web pages in our own Edge")} on={s.web.own_edge} onChange={(v) => put("web.own_edge", v)} />
      </Setting>
    </Group>
  );
}
