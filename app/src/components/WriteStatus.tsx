import { createMotion, Text, View } from "nsh";
import { t } from "nsh/i18n";
import type { Cap, WriteReport, WriteResult } from "openrose";
import { IconButton, Spinner } from "shadcn-nsh";
import { colors } from "shadcn-nsh/theme";
import { clearWrite, isPending, writeOf } from "../rose/store";
import { AppIcon, motion, type IconName, type IconTone } from "../ui";

const results: Record<WriteResult, { icon: IconName; tone: IconTone }> = {
  confirmed: { icon: "circle-check", tone: "success" },
  mismatch: { icon: "circle-x", tone: "destructive" },
  unconfirmed: { icon: "alert", tone: "warning" },
  invalid: { icon: "circle-x", tone: "destructive" },
  firmware: { icon: "alert", tone: "warning" },
  transport: { icon: "circle-x", tone: "destructive" },
  closed: { icon: "circle-x", tone: "destructive" },
};

/** What a write outcome says. "Confirmed" is only said when the device reported the value; nothing says "done" for a write alone. */
function outcomeText(report: WriteReport): string {
  switch (report.result) {
    case "firmware":
      return t("write.firmware", { min: report.minFirmware ?? "?", current: report.currentFirmware ?? t("write.firmwareUnknown") });
    case "invalid":
    case "transport":
      return `${t(`write.${report.result}`)}${report.message ? `: ${report.message}` : ""}`;
    default:
      return t(`write.${report.result}`);
  }
}

function Done(props: { cap: Cap; report: WriteReport }) {
  const look = () => results[props.report.result];
  const enter = createMotion({ enter: motion.enter.rise });
  return (
    <View
      style={enter.style}
      testID={`write-${props.cap}-${props.report.result}`}
      role="text"
      class="flex-row items-center gap-2"
    >
      <AppIcon name={look().icon} size="sm" tone={look().tone} />
      <Text class="flex-1 text-xs text-muted-foreground">{outcomeText(props.report)}</Text>
      <If when={props.report.result !== "confirmed"}>
        <IconButton
          variant="ghost"
          size="sm"
          accessibilityLabel={t("write.dismiss")}
          onPress={() => clearWrite(props.cap)}
        >
          <AppIcon name="x" size="sm" tone="muted" />
        </IconButton>
      </If>
    </View>
  );
}

/**
 * The write state of one capability under its control: pending while the command is on its way, then the
 * session's outcome (confirmed, mismatch, unconfirmed) or why nothing was written.
 */
export function WriteStatus(props: { cap: Cap }) {
  const entry = () => writeOf(props.cap);
  const pending = () => (
    <View testID={`write-${props.cap}-pending`} class="flex-row items-center gap-2" role="text">
      <Spinner size="sm" tint={colors.mutedForeground} />
      <Text class="text-xs text-muted-foreground">{t("write.pending")}</Text>
    </View>
  );
  return (
    <If when={entry()} else={isPending(props.cap) ? pending() : undefined}>
      {(e) => (
        <If when={e().phase === "done" && e().report} else={pending()}>
          {(report) => <Done cap={props.cap} report={report() as WriteReport} />}
        </If>
      )}
    </If>
  );
}
