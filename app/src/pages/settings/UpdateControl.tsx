import { appInfo, View } from "nsh";
import { t } from "nsh/i18n";
import { BasicComponent, Button, HorizontalDivider, Icon, SwitchPreference } from "nsh-miuix";
import {
  checkForUpdate,
  checking,
  chooseUpdateChannel,
  chooseUpdateCheck,
  lastCheck,
  openOffer,
  updateChannel,
  updateCheckOn,
  updateOffer,
} from "../../state/update";
import { Section, useCopied } from "../../ui";
import { channels } from "../../lib/version";
import { PreferenceChoice } from "../../components/Choice";

/**
 * The 更新 card (`update.ts`): whether the app checks at launch, the channel it follows, and the newest release found
 * with the way to its page, or a button that checks now.
 */
export function UpdateControl() {
  const { copied, mark: markCopied } = useCopied();
  const status = () => {
    if (checking()) return t("update.checking");
    if (updateOffer()) return copied() ? t("update.copied") : t(`update.channelNote.${updateOffer()!.channel}`);
    if (lastCheck() === "upToDate") return t("update.upToDate");
    if (lastCheck() === "failed") return t("update.failed");
    return t(updateCheckOn() ? "update.autoOn" : "update.autoOff");
  };
  return (
    <Section title={t("update.title")} testID="update">
      <SwitchPreference
        testID="update-auto"
        title={t("update.auto")}
        summary={t(updateCheckOn() ? "update.autoHint" : "update.autoOffHint")}
        startAction={
          <View class="size-6 items-center justify-center">
            <Icon name="Refresh" pixelSize={20} class="text-muted-foreground" />
          </View>
        }
        checked={updateCheckOn()}
        accessibilityLabel={t("update.auto")}
        onChange={({ checked }) => chooseUpdateCheck(checked)}
      />
      <HorizontalDivider />
      <PreferenceChoice
        icon="Update"
        title={t("update.channel")}
        summary={t(`update.channelHint.${updateChannel()}`)}
        options={channels.map((value) => ({ value, label: t(`update.channel.${value}`) }))}
        value={updateChannel()}
        placeholder={t("choice.placeholder")}
        testID="update-channel"
        onChange={chooseUpdateChannel}
      />
      <HorizontalDivider />
      <BasicComponent
        interactive={false}
        testID="update-status"
        title={
          updateOffer()
            ? t("update.available", { version: updateOffer()!.version })
            : t("update.current", { version: appInfo().version ?? "—" })
        }
        summary={status()}
        startAction={
          <View class="size-6 items-center justify-center">
            <Icon
              name="AppUpdate"
              pixelSize={20}
              class={updateOffer() ? "text-primary" : "text-muted-foreground"}
            />
          </View>
        }
        endAction={
          <If
            when={!!updateOffer()}
            else={
              <Button
                size="sm"
                loading={checking()}
                testID="update-check"
                onPress={() => void checkForUpdate()}
              >
                {t("update.check")}
              </Button>
            }
          >
            <Button
              size="sm"
              variant="primary"
              testID="update-open"
              onPress={() => void openOffer().then((result) => result === "copied" && markCopied())}
            >
              {t("update.open")}
            </Button>
          </If>
        }
      />
    </Section>
  );
}
