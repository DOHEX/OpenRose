import { appInfo, Text, View } from "nsh";
import { t } from "nsh/i18n";
import { Icon } from "nsh-icon";
import { CircleArrowDown, GitBranch, RefreshCw } from "nsh-icon-lucide";
import { BasicComponent, Button, HorizontalDivider, SwitchPreference } from "nsh-miuix";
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
} from "../update";
import { Section, useCopied } from "../ui";
import { channels } from "../version";
import { Choice } from "./Choice";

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
    <Section title={t("update.title")} testID="update" padded={false}>
      <SwitchPreference
        testID="update-auto"
        title={t("update.auto")}
        summary={t(updateCheckOn() ? "update.autoHint" : "update.autoOffHint")}
        startAction={
          <View class="size-6 items-center justify-center">
            <Icon icon={RefreshCw} size={20} class="text-muted-foreground" />
          </View>
        }
        checked={updateCheckOn()}
        accessibilityLabel={t("update.auto")}
        onChange={({ checked }) => chooseUpdateCheck(checked)}
      />
      <HorizontalDivider />
      <View class="gap-2.5 px-4 py-3.5">
        <View class="flex-row items-center gap-3">
          <View class="size-6 shrink-0 items-center justify-center">
            <Icon icon={GitBranch} size={20} class="text-muted-foreground" />
          </View>
          <View class="min-w-0 flex-1 gap-0.5">
            <Text class="text-base text-foreground">{t("update.channel")}</Text>
            <Text class="text-sm text-muted-foreground">{t(`update.channelHint.${updateChannel()}`)}</Text>
          </View>
        </View>
        <Choice
          options={channels.map((value) => ({ value, label: t(`update.channel.${value}`) }))}
          value={updateChannel()}
          accessibilityLabel={t("update.channel")}
          placeholder={t("choice.placeholder")}
          testID="update-channel"
          onChange={chooseUpdateChannel}
        />
      </View>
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
              icon={CircleArrowDown}
              size={20}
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
                variant="default"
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
