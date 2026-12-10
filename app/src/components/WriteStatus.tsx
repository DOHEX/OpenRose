import { createMotion, signal, Text, View } from "nsh";
import { t } from "nsh/i18n";
import { Icon } from "nsh-icon";
import { CircleCheck, CircleX, TriangleAlert, X } from "nsh-icon-lucide";
import type { Cap, WriteReport, WriteResult } from "openrose";
import { Button, IconButton, Spinner } from "shadcn-nsh";
import { colors } from "shadcn-nsh/theme";
import { chooseProblemPrompt, offersReport, problemPromptOn, report, settleReport } from "../report";
import { clearWrite, isPending, writeOf } from "../rose/store";
import { motion } from "../ui";

const results: Record<WriteResult, { icon: string; tone: string }> = {
  confirmed: { icon: CircleCheck, tone: "text-success" },
  mismatch: { icon: CircleX, tone: "text-destructive" },
  unconfirmed: { icon: TriangleAlert, tone: "text-warning" },
  invalid: { icon: CircleX, tone: "text-destructive" },
  firmware: { icon: TriangleAlert, tone: "text-warning" },
  transport: { icon: CircleX, tone: "text-destructive" },
  closed: { icon: CircleX, tone: "text-destructive" },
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

/**
 * The offer under a write that did not take: send this session's log to the issue form, or stop offering. Once per
 * model and capability (`report.ts`).
 */
function ReportOffer(props: { cap: Cap; report: WriteReport }) {
  const sent = signal<"opened" | "copied" | null>(null);
  const enter = createMotion({ enter: motion.enter.rise });
  return (
    <View style={enter.style} testID={`report-${props.cap}`} class="gap-2 pl-6">
      <Text class="text-xs text-muted-foreground">
        {t(sent() === "opened" ? "report.opened" : sent() === "copied" ? "report.copied" : "report.hint")}
      </Text>
      <If when={!sent()}>
        <View class="flex-row flex-wrap gap-2">
          <Button
            size="sm"
            variant="outline"
            testID={`report-${props.cap}-send`}
            onPress={() => void report({ cap: props.cap, result: props.report.result }).then(sent.set)}
          >
            {t("report.send")}
          </Button>
          <Button
            size="sm"
            variant="ghost"
            testID={`report-${props.cap}-never`}
            onPress={() => chooseProblemPrompt(false)}
          >
            {t("report.never")}
          </Button>
        </View>
      </If>
    </View>
  );
}

function Done(props: { cap: Cap; report: WriteReport }) {
  const look = () => results[props.report.result];
  const enter = createMotion({ enter: motion.enter.rise });
  // Read once: reporting retires the offer for later writes, while this outcome keeps its "copied" note.
  const offered = offersReport(props.cap, props.report.result);
  return (
    <View class="gap-2">
      <View
        style={enter.style}
        testID={`write-${props.cap}-${props.report.result}`}
        role="text"
        class="flex-row items-center gap-2"
      >
        <Icon icon={look().icon} class={look().tone} />
        <Text class="flex-1 text-xs text-muted-foreground">{outcomeText(props.report)}</Text>
        <If when={props.report.result !== "confirmed"}>
          <IconButton
            variant="ghost"
            size="sm"
            accessibilityLabel={t("write.dismiss")}
            onPress={() => {
              // Closing an outcome that carried the offer declines it for this capability.
              if (offered) settleReport(props.cap);
              clearWrite(props.cap);
            }}
          >
            <Icon icon={X} class="text-muted-foreground" />
          </IconButton>
        </If>
      </View>
      <If when={offered && problemPromptOn()}>
        <ReportOffer cap={props.cap} report={props.report} />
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
