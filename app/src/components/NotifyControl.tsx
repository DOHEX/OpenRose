import { LayoutAnimation, signal, View } from "nsh";
import { t } from "nsh/i18n";
import { Icon } from "nsh-icon";
import { Battery, Bell, Clock, PanelsTopLeft } from "nsh-icon-lucide";
import {
  Button,
  Card,
  CardContent,
  CardHeader,
  CardTitle,
  Item,
  ItemActions,
  ItemContent,
  ItemDescription,
  ItemMedia,
  ItemTitle,
  Separator,
  Switch,
} from "shadcn-nsh";
import { chooseIslandTimeout, choosePrompt, islandTimeout, islandTimeouts, promptOn } from "../prompt";
import { openBatterySettings, setCompanion, state } from "../rose/store";
import { cardRow } from "../ui";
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
            <Item size="sm" style={cardRow}>
              <ItemMedia class="size-6">
                <Icon icon={Bell} size={20} class="text-muted-foreground" />
              </ItemMedia>
              <ItemContent>
                <ItemTitle>{t("notify.connection")}</ItemTitle>
                <ItemDescription>{refused() ?? t("notify.connectionHint")}</ItemDescription>
              </ItemContent>
              <ItemActions>
                <Switch
                  checked={state().companion === true}
                  accessibilityLabel={t("notify.connection")}
                  testID="companion"
                  onCheckedChange={(checked) => void setCompanion(checked).then(refused.set)}
                />
              </ItemActions>
            </Item>
          </If>
          <If when={prompt()}>
            <If when={companion()}>
              <Separator />
            </If>
            <Item size="sm" style={cardRow} testID="prompt">
              <ItemMedia class="size-6">
                <Icon icon={PanelsTopLeft} size={20} class="text-muted-foreground" />
              </ItemMedia>
              <ItemContent>
                <ItemTitle>{t(state().island ? "notify.promptIsland" : "notify.promptFocus")}</ItemTitle>
                <ItemDescription>{t(promptOn() ? "notify.promptOn" : "notify.promptOff")}</ItemDescription>
              </ItemContent>
              <ItemActions>
                <Switch
                  checked={promptOn()}
                  accessibilityLabel={t(state().island ? "notify.promptIsland" : "notify.promptFocus")}
                  testID="prompt-switch"
                  onCheckedChange={(checked) => {
                    // The island time row comes and goes with the switch; the rows below glide.
                    LayoutAnimation.easeInEaseOut();
                    choosePrompt(checked);
                  }}
                />
              </ItemActions>
            </Item>
            <If when={state().island === true && promptOn()}>
              <View class="gap-2.5" testID="island-timeout">
                <Item size="sm" style={cardRow}>
                  <ItemMedia class="size-6">
                    <Icon icon={Clock} size={20} class="text-muted-foreground" />
                  </ItemMedia>
                  <ItemContent>
                    <ItemTitle>{t("notify.islandTimeout")}</ItemTitle>
                  </ItemContent>
                </Item>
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
            <Item size="sm" style={cardRow} testID="background">
              <ItemMedia class="size-6">
                <Icon icon={Battery} size={20} class={state().batteryRestricted ? "text-warning" : "text-muted-foreground"} />
              </ItemMedia>
              <ItemContent>
                <ItemTitle>{t("notify.background")}</ItemTitle>
                <ItemDescription>
                  {failed() ?? t(state().batteryRestricted ? "notify.backgroundRestricted" : "notify.backgroundFree")}
                </ItemDescription>
              </ItemContent>
              <If when={state().batteryRestricted}>
                <ItemActions>
                  <Button
                    size="sm"
                    variant="outline"
                    testID="background-settings"
                    accessibilityLabel={t("notify.backgroundOpenLabel")}
                    onPress={() => void openBatterySettings().then(failed.set)}
                  >
                    {t("notify.backgroundOpen")}
                  </Button>
                </ItemActions>
              </If>
            </Item>
          </If>
        </CardContent>
      </Card>
    </If>
  );
}
