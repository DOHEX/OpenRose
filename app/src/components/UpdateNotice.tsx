import { createMotion, Text, View } from "nsh";
import { t } from "nsh/i18n";
import { Icon } from "nsh-icon";
import { CircleArrowDown } from "nsh-icon-lucide";
import { Alert, AlertDescription, AlertTitle, Button } from "shadcn-nsh";
import { dismissOffer, noticeShown, openOffer, updateOffer } from "../update";
import { motion, useCopied } from "../ui";

/**
 * Leads the 设备 tab while a newer release is offered (`update.ts`): its version and channel, 查看 to open the
 * release page, and 稍后 to close it for this version. The 更新 card in 设置 keeps the offer.
 */
export function UpdateNotice() {
  return (
    <If when={noticeShown()}>
      <Notice />
    </If>
  );
}

function Notice() {
  const enter = createMotion({ enter: motion.enter.rise });
  const { copied, mark: markCopied } = useCopied();
  const offer = () => updateOffer();
  return (
    <View style={enter.style}>
      <Alert testID="update-notice">
        <Icon icon={CircleArrowDown} class="text-primary" />
        <AlertTitle>{t("update.available", { version: offer()?.version ?? "" })}</AlertTitle>
        <AlertDescription>
          <Text class="text-xs text-muted-foreground">
            {copied() ? t("update.copied") : t(`update.channelNote.${offer()?.channel ?? "stable"}`)}
          </Text>
          <View class="flex-row flex-wrap gap-2">
            <Button
              size="sm"
              testID="update-notice-open"
              onPress={() => void openOffer().then((result) => result === "copied" && markCopied())}
            >
              {t("update.open")}
            </Button>
            <Button size="sm" variant="ghost" testID="update-notice-dismiss" onPress={dismissOffer}>
              {t("update.later")}
            </Button>
          </View>
        </AlertDescription>
      </Alert>
    </View>
  );
}
