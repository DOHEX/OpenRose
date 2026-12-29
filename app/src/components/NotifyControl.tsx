import { LayoutAnimation, signal, Text, View } from "nsh";
import { t } from "nsh/i18n";
import { Icon } from "nsh-icon";
import { Battery, Bell, Clock, PanelsTopLeft } from "nsh-icon-lucide";
import { BasicComponent, Button, HorizontalDivider, SwitchPreference } from "nsh-miuix";
import { chooseIslandTimeout, choosePrompt, islandTimeout, islandTimeouts, promptOn } from "../prompt";
import { openBatterySettings, setCompanion, state } from "../rose/store";
import { Section } from "../ui";
import { Choice } from "./Choice";

/**
 * The notification settings (Android; absent elsewhere): connection notification, super island / focus notification
 * prompt, island timeout, and background running status.
 */
export function NotifyControl() {
  const refused = signal<string | null>(null);
  const failed = signal<string | null>(null);
  const companion = () => state().companion != null;
  const prompt = () => state().island != null;
  const battery = () => state().batteryRestricted != null;
  return (
    <If when={companion() || prompt() || battery()}>
      <Section title={t("notify.title")} testID="notify" padded={false}>
        <If when={companion()}>
          <SwitchPreference
            testID="companion"
            title={t("notify.connection")}
            summary={refused() ?? t("notify.connectionHint")}
            startAction={
              <View class="size-6 items-center justify-center">
                <Icon icon={Bell} size={20} class="text-muted-foreground" />
              </View>
            }
            checked={state().companion === true}
            accessibilityLabel={t("notify.connection")}
            onChange={({ checked }) => void setCompanion(checked).then(refused.set)}
          />
        </If>
        <If when={prompt()}>
          <If when={companion()}>
            <HorizontalDivider />
          </If>
          <View testID="prompt">
            <SwitchPreference
              testID="prompt-switch"
              title={t(state().island ? "notify.promptIsland" : "notify.promptFocus")}
              summary={t(promptOn() ? "notify.promptOn" : "notify.promptOff")}
              startAction={
                <View class="size-6 items-center justify-center">
                  <Icon icon={PanelsTopLeft} size={20} class="text-muted-foreground" />
                </View>
              }
              checked={promptOn()}
              accessibilityLabel={t(state().island ? "notify.promptIsland" : "notify.promptFocus")}
              onChange={({ checked }) => {
                LayoutAnimation.easeInEaseOut();
                choosePrompt(checked);
              }}
            />
          </View>
          <If when={state().island === true && promptOn()}>
            <View class="gap-2.5 px-4 pb-3.5 pt-1" testID="island-timeout">
              <View class="flex-row items-center gap-3">
                <View class="size-6 shrink-0 items-center justify-center">
                  <Icon icon={Clock} size={20} class="text-muted-foreground" />
                </View>
                <Text class="flex-1 text-base text-foreground">{t("notify.islandTimeout")}</Text>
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
          <HorizontalDivider />
        </If>
        <If when={battery()}>
          <BasicComponent
            interactive={false}
            testID="background"
            title={t("notify.background")}
            summary={failed() ?? t(state().batteryRestricted ? "notify.backgroundRestricted" : "notify.backgroundFree")}
            startAction={
              <View class="size-6 items-center justify-center">
                <Icon icon={Battery} size={20} class={state().batteryRestricted ? "text-warning" : "text-muted-foreground"} />
              </View>
            }
            endAction={
              <If when={state().batteryRestricted}>
                <Button
                  size="sm"
                  variant="default"
                  testID="background-settings"
                  accessibilityLabel={t("notify.backgroundOpenLabel")}
                  onPress={() => void openBatterySettings().then(failed.set)}
                >
                  {t("notify.backgroundOpen")}
                </Button>
              </If>
            }
          />
        </If>
      </Section>
    </If>
  );
}
