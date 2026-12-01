import { signal, Text, View } from "nsh";
import { t } from "nsh/i18n";
import { Button, Card, CardContent, CardHeader, CardTitle, Separator, Switch } from "shadcn-nsh";
import { openBatterySettings, setCompanion, state } from "../rose/store";
import { AppIcon } from "../ui";

/**
 * The notification settings (Android; absent elsewhere). The connection notification (Android 13+): when on, the
 * headphones connecting to the phone shows their battery in a notification, even with the app closed. The switch
 * shows what the system reports, so it turns on only once the user confirmed the system's dialog. Background
 * running (where the battery saver freezes apps): whether the notification keeps updating, with the way to the
 * app's battery settings while it would not.
 */
export function NotifyControl() {
  const refused = signal<string | null>(null);
  const failed = signal<string | null>(null);
  const companion = () => state().companion != null;
  const battery = () => state().batteryRestricted != null;
  return (
    <If when={companion() || battery()}>
      <Card testID="notify">
        <CardHeader>
          <CardTitle>{t("notify.title")}</CardTitle>
        </CardHeader>
        <CardContent class="gap-3">
          <If when={companion()}>
            <View class="flex-row items-center gap-3">
              <View class="size-6 items-center justify-center">
                <AppIcon name="bell" size="md" tone="muted" />
              </View>
              <View class="min-w-0 flex-1 gap-0.5">
                <Text class="text-sm font-medium text-foreground">{t("notify.connection")}</Text>
                <Text class="text-xs text-muted-foreground">{refused() ?? t("notify.connectionHint")}</Text>
              </View>
              <Switch
                checked={state().companion === true}
                accessibilityLabel={t("notify.connection")}
                testID="companion"
                onChange={({ checked }) => void setCompanion(checked).then(refused.set)}
              />
            </View>
          </If>
          <If when={companion() && battery()}>
            <Separator />
          </If>
          <If when={battery()}>
            <View class="flex-row items-center gap-3" testID="background">
              <View class="size-6 items-center justify-center">
                <AppIcon name="battery" size="md" tone={state().batteryRestricted ? "warning" : "muted"} />
              </View>
              <View class="min-w-0 flex-1 gap-0.5">
                <Text class="text-sm font-medium text-foreground">{t("notify.background")}</Text>
                <Text class="text-xs text-muted-foreground">
                  {failed() ?? t(state().batteryRestricted ? "notify.backgroundRestricted" : "notify.backgroundFree")}
                </Text>
              </View>
              <If when={state().batteryRestricted}>
                <Button
                  size="sm"
                  variant="outline"
                  testID="background-settings"
                  accessibilityLabel={t("notify.backgroundOpenLabel")}
                  onPress={() => void openBatterySettings().then(failed.set)}
                >
                  {t("notify.backgroundOpen")}
                </Button>
              </If>
            </View>
          </If>
        </CardContent>
      </Card>
    </If>
  );
}
