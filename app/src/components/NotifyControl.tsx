import { LayoutAnimation, signal, Text, View } from "nsh";
import { t } from "nsh/i18n";
import { Button, Card, CardContent, CardHeader, CardTitle, Separator, Switch } from "shadcn-nsh";
import { chooseIslandTimeout, choosePrompt, islandTimeout, islandTimeouts, promptOn } from "../prompt";
import { openBatterySettings, setCompanion, state } from "../rose/store";
import { AppIcon } from "../ui";
import { Choice } from "./Choice";

/**
 * The notification settings (Android; absent elsewhere). The connection notification (Android 13+): when on, the
 * headphones connecting to the phone shows their battery in a notification, even with the app closed. The switch
 * shows what the system reports, so it turns on only once the user confirmed the system's dialog. The connection
 * prompt, where the system has focus notifications (`state().island`): whether the notification pops up as the super
 * island / focus notification or stays quiet in the shade, and how long the island stays. Background running (where
 * the battery saver freezes apps): whether the notification keeps updating, with the way to the app's battery
 * settings while it would not.
 */
export function NotifyControl() {
  const refused = signal<string | null>(null);
  const failed = signal<string | null>(null);
  const companion = () => state().companion != null;
  const prompt = () => state().island != null;
  const battery = () => state().batteryRestricted != null;
  return (
    <If when={companion() || prompt() || battery()}>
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
          <If when={prompt()}>
            <If when={companion()}>
              <Separator />
            </If>
            <View class="flex-row items-center gap-3" testID="prompt">
              <View class="size-6 items-center justify-center">
                <AppIcon name="layout" size="md" tone="muted" />
              </View>
              <View class="min-w-0 flex-1 gap-0.5">
                <Text class="text-sm font-medium text-foreground">
                  {t(state().island ? "notify.promptIsland" : "notify.promptFocus")}
                </Text>
                <Text class="text-xs text-muted-foreground">
                  {t(promptOn() ? "notify.promptOn" : "notify.promptOff")}
                </Text>
              </View>
              <Switch
                checked={promptOn()}
                accessibilityLabel={t(state().island ? "notify.promptIsland" : "notify.promptFocus")}
                testID="prompt-switch"
                onChange={({ checked }) => {
                  // The island time row comes and goes with the switch; the rows below glide.
                  LayoutAnimation.easeInEaseOut();
                  choosePrompt(checked);
                }}
              />
            </View>
            <If when={state().island === true && promptOn()}>
              <View class="gap-2.5" testID="island-timeout">
                <View class="flex-row items-center gap-3">
                  <View class="size-6 items-center justify-center">
                    <AppIcon name="clock" size="md" tone="muted" />
                  </View>
                  <Text class="min-w-0 flex-1 text-sm font-medium text-foreground">{t("notify.islandTimeout")}</Text>
                </View>
                <Choice
                  options={islandTimeouts.map((value) => ({ value, label: t(`notify.islandTimeout.${value}`) }))}
                  value={islandTimeout()}
                  accessibilityLabel={t("notify.islandTimeout")}
                  placeholder={t("choice.placeholder")}
                  testID="island-timeout-choice"
                  onChange={chooseIslandTimeout}
                />
              </View>
            </If>
          </If>
          <If when={(companion() || prompt()) && battery()}>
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
