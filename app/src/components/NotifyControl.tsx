import { signal, Text, View } from "nsh";
import { t } from "nsh/i18n";
import { Card, CardContent, CardHeader, CardTitle, Switch } from "shadcn-nsh";
import { setCompanion, state } from "../rose/store";
import { AppIcon } from "../ui";

/**
 * The connection notification (Android 13+; absent elsewhere): when on, the headphones connecting to the phone shows
 * their battery in a notification, even with the app closed. The switch shows what the system reports, so it turns
 * on only once the user confirmed the system's dialog.
 */
export function NotifyControl() {
  const refused = signal<string | null>(null);
  return (
    <If when={state().companion != null}>
      <Card testID="notify">
        <CardHeader>
          <CardTitle>{t("notify.title")}</CardTitle>
        </CardHeader>
        <CardContent>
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
        </CardContent>
      </Card>
    </If>
  );
}
