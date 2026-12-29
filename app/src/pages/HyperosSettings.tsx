import { Text, View } from "nsh";
import { t } from "nsh/i18n";
import { Icon } from "nsh-icon";
import { Wind } from "nsh-icon-lucide";
import { Choice } from "../components/Choice";
import { chooseSystemOff, systemOff, systemOffModes } from "../hyperos";
import { named } from "../i18n";
import { Page, Section } from "../ui";

/**
 * HyperOS integration (Android, while the LSPosed module is enabled; from the device menu): how Xiaomi's screens'
 * noise modes map onto the device's. These are the app's choices, not the device's settings: no write, no outcome,
 * they take effect at once.
 */
export function HyperosSettingsPage() {
  return (
    <Page testID="sub-hyperos">
      <Section title={t("hyperos.noise")} testID="hyperos-noise" padded>
        <View class="gap-2.5">
          <View class="flex-row items-center gap-3">
            <View class="size-6 shrink-0 items-center justify-center">
              <Icon icon={Wind} size={20} class="text-muted-foreground" />
            </View>
            <View class="min-w-0 flex-1 gap-0.5">
              <Text class="text-sm font-medium text-foreground">{t("hyperos.off")}</Text>
              <Text class="text-xs text-muted-foreground">{t("hyperos.offHint")}</Text>
            </View>
          </View>
          <Choice
            options={systemOffModes.map((value) => ({ value, label: named("noise", value) }))}
            value={systemOff()}
            accessibilityLabel={t("hyperos.off")}
            placeholder={t("choice.placeholder")}
            testID="hyperos-off"
            onChange={chooseSystemOff}
          />
        </View>
      </Section>
    </Page>
  );
}
