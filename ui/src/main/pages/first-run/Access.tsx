import { useApp } from "../../../shared/store";
import { AccessChoice, TrustChoice } from "../Settings";
import { t } from "../../../lang";

export function Access() {
  const { app, set } = useApp();
  return (
    <div className="fr-wide">
      <h1 className="fr-h">{t("How much may it do?")}</h1>
      <p className="sub">{t("You can change this any time in Settings.")}</p>
      <AccessChoice onPick={(v) => set("control.access", v)} />
      <p className="faint small">{t("Stop always works, and your blocked apps stay blocked.")}</p>
      {app.settings.control.access === "standard" && (
        <>
          <p className="fr-q">{t("When should it ask you?")}</p>
          <TrustChoice recommend />
        </>
      )}
    </div>
  );
}
