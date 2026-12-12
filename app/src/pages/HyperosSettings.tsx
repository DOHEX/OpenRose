import { t } from "nsh/i18n";
import { Icon } from "nsh-icon";
import { Wind } from "nsh-icon-lucide";
import { Card, CardContent, CardHeader, CardTitle, Item, ItemContent, ItemDescription, ItemMedia, ItemTitle } from "shadcn-nsh";
import { Choice } from "../components/Choice";
import { chooseSystemOff, systemOff, systemOffModes } from "../hyperos";
import { named } from "../i18n";
import { cardRow, Page } from "../ui";

/**
 * HyperOS integration (Android, while the LSPosed module is enabled; from the device menu): how Xiaomi's screens'
 * noise modes map onto the device's. These are the app's choices, not the device's settings: no write, no outcome,
 * they take effect at once.
 */
export function HyperosSettingsPage() {
  return (
    <Page testID="sub-hyperos">
      <Card testID="hyperos-noise">
        <CardHeader>
          <CardTitle>{t("hyperos.noise")}</CardTitle>
        </CardHeader>
        <CardContent class="gap-2.5">
          <Item size="sm" style={cardRow}>
            <ItemMedia class="size-6">
              <Icon icon={Wind} size={20} class="text-muted-foreground" />
            </ItemMedia>
            <ItemContent>
              <ItemTitle>{t("hyperos.off")}</ItemTitle>
              <ItemDescription>{t("hyperos.offHint")}</ItemDescription>
            </ItemContent>
          </Item>
          <Choice
            options={systemOffModes.map((value) => ({ value, label: named("noise", value) }))}
            value={systemOff()}
            accessibilityLabel={t("hyperos.off")}
            placeholder={t("choice.placeholder")}
            testID="hyperos-off"
            onChange={chooseSystemOff}
          />
        </CardContent>
      </Card>
    </Page>
  );
}
