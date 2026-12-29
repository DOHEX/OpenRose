import { t } from "nsh/i18n";
import { PreferenceChoice } from "../components/Choice";
import { chooseSystemOff, systemOff, systemOffModes } from "../state/hyperos";
import { named } from "../app/i18n";
import { Page, Section } from "../ui";

/**
 * HyperOS integration (Android, while the LSPosed module is enabled; from the device menu): how Xiaomi's screens'
 * noise modes map onto the device's. These are the app's choices, not the device's settings: no write, no outcome,
 * they take effect at once.
 */
export function HyperosSettingsPage() {
  return (
    <Page testID="sub-hyperos">
      <Section title={t("hyperos.noise")} testID="hyperos-noise">
        <PreferenceChoice
          icon="NoiseCancellation"
          title={t("hyperos.off")}
          summary={t("hyperos.offHint")}
          options={systemOffModes.map((value) => ({ value, label: named("noise", value) }))}
          value={systemOff()}
          placeholder={t("choice.placeholder")}
          testID="hyperos-off"
          onChange={chooseSystemOff}
        />
      </Section>
    </Page>
  );
}
