import { Text, View } from "nsh";
import { t } from "nsh/i18n";
import { CircleArrowDown } from "nsh-icon-lucide";
import { Button } from "nsh-miuix";
import { Presence } from "nsh-presence";
import { dismissOffer, noticeShown, openOffer, updateOffer } from "../update";
import { Alert, motion, useCopied } from "../ui";
import type { Offer } from "../version";

/**
 * Leads the 设备 tab while a newer release is offered (`update.ts`): its version and channel, 查看 to open the
 * release page, and 稍后 to close it for this version. The 更新 card in 设置 keeps the offer.
 */
export function UpdateNotice() {
  let last: Offer | null = null;
  const offer = () => {
    const current = updateOffer();
    if (current) last = current;
    return current ?? last;
  };
  return (
    <Presence
      show={noticeShown()}
      appear
      style={motion.presence.rise.style}
      startingStyle={motion.presence.rise.startingStyle}
      endingStyle={motion.presence.rise.endingStyle}
    >
      <Notice offer={offer} />
    </Presence>
  );
}

function Notice(props: { offer: () => Offer | null }) {
  const { copied, mark: markCopied } = useCopied();
  return (
    <Alert
      icon={CircleArrowDown}
      title={t("update.available", { version: props.offer()?.version ?? "" })}
      testID="update-notice"
    >
      <Text class="text-xs text-muted-foreground">
        {copied() ? t("update.copied") : t(`update.channelNote.${props.offer()?.channel ?? "stable"}`)}
      </Text>
      <View class="flex-row flex-wrap gap-2">
        <Button
          size="sm"
          variant="primary"
          testID="update-notice-open"
          onPress={() => void openOffer().then((result) => result === "copied" && markCopied())}
        >
          {t("update.open")}
        </Button>
        <Button size="sm" variant="ghost" testID="update-notice-dismiss" onPress={dismissOffer}>
          {t("update.later")}
        </Button>
      </View>
    </Alert>
  );
}
