import { signal, Text, View } from "nsh";
import { t } from "nsh/i18n";
import { Icon } from "nsh-icon";
import { CircleCheck, CircleX, TriangleAlert, X } from "nsh-icon-lucide";
import { Presence } from "nsh-presence";
import type { Cap } from "openrose";
import { Button, IconButton, Spinner } from "shadcn-nsh";
import { colors } from "shadcn-nsh/theme";
import { chooseProblemPrompt, offersReport, problemPromptOn, refusedInCase, report, settleReport } from "../report";
import { useSource, type Source } from "../rose/source";
import type { ShownReport } from "../rose/store";
import { motion } from "../ui";

const results: Record<ShownReport["result"], { icon: string; tone: string }> = {
  confirmed: { icon: CircleCheck, tone: "text-success" },
  mismatch: { icon: CircleX, tone: "text-destructive" },
  unconfirmed: { icon: TriangleAlert, tone: "text-warning" },
  invalid: { icon: CircleX, tone: "text-destructive" },
  firmware: { icon: TriangleAlert, tone: "text-warning" },
  transport: { icon: CircleX, tone: "text-destructive" },
  closed: { icon: CircleX, tone: "text-destructive" },
  switching: { icon: TriangleAlert, tone: "text-warning" },
  offline: { icon: CircleX, tone: "text-destructive" },
  outdated: { icon: TriangleAlert, tone: "text-warning" },
};

/** What a write outcome says. "Confirmed" is only said when the device reported the value; nothing says "done" for a write alone. */
function outcomeText(report: ShownReport): string {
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
function ReportOffer(props: { cap: Cap; report: ShownReport; source: Source }) {
  const sent = signal<"opened" | "copied" | null>(null);
  return (
    <View testID={`report-${props.cap}`} class="gap-2 pl-6">
      <Text class="text-xs text-muted-foreground">
        {t(sent() === "opened" ? "report.opened" : sent() === "copied" ? "report.copied" : "report.hint")}
      </Text>
      <If when={!sent()}>
        <View class="flex-row flex-wrap gap-2">
          <Button
            size="sm"
            variant="outline"
            testID={`report-${props.cap}-send`}
            onPress={() => void report({ cap: props.cap, result: props.report.result, log: props.report.log, source: props.source }).then(sent.set)}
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

function Done(props: { cap: Cap; report: ShownReport; source: Source }) {
  const inCase = refusedInCase(props.cap, props.report.result, props.source);
  const look = inCase ? results.unconfirmed : results[props.report.result];
  const offered = offersReport(props.cap, props.report.result, props.source);
  return (
    <View class="gap-2">
      <View
        testID={`write-${props.cap}-${props.report.result}`}
        role="text"
        class="flex-row items-center gap-2"
      >
        <Icon icon={look.icon} class={look.tone} />
        <Text class="flex-1 text-xs text-muted-foreground">
          {inCase ? t("write.noiseModeInCase") : outcomeText(props.report)}
        </Text>
        <If when={props.report.result !== "confirmed"}>
          <IconButton
            variant="ghost"
            size="sm"
            accessibilityLabel={t("write.dismiss")}
            onPress={() => {
              if (offered) settleReport(props.cap, props.source);
              props.source.clearWrite(props.cap);
            }}
          >
            <Icon icon={X} class="text-muted-foreground" />
          </IconButton>
        </If>
      </View>
      <Presence
        show={offered && problemPromptOn()}
        appear
        style={motion.presence.rise.style}
        startingStyle={motion.presence.rise.startingStyle}
        endingStyle={motion.presence.rise.endingStyle}
      >
        <ReportOffer cap={props.cap} report={props.report} source={props.source} />
      </Presence>
    </View>
  );
}

/**
 * The write state of one capability under its control: pending while the command is on its way, then the
 * session's outcome (confirmed, mismatch, unconfirmed) or why nothing was written. A command the device never reports
 * shows nothing once written.
 */
export function WriteStatus(props: { cap: Cap }) {
  const src = useSource();
  const entry = () => src.writeOf(props.cap);
  const pending = () => {
    const e = entry();
    return e ? !(e.phase === "done" && e.report) : src.isPending(props.cap);
  };
  const activeReport = (): ShownReport | null => {
    const e = entry();
    return e?.phase === "done" && e.report ? (e.report as ShownReport) : null;
  };
  let lastReport: ShownReport | null = null;
  const shownReport = () => {
    const current = activeReport();
    if (current) lastReport = current;
    return current ?? lastReport;
  };
  return (
    <If
      when={!pending()}
      else={
        <View testID={`write-${props.cap}-pending`} class="flex-row items-center gap-2" role="text">
          <Spinner size="sm" tint={colors.mutedForeground} />
          <Text class="text-xs text-muted-foreground">{t("write.pending")}</Text>
        </View>
      }
    >
      <Presence
        show={activeReport() != null}
        appear
        style={motion.presence.rise.style}
        startingStyle={motion.presence.rise.startingStyle}
        endingStyle={motion.presence.rise.endingStyle}
      >
        <If when={shownReport()}>{(r) => <Done cap={props.cap} report={r()} source={src} />}</If>
      </Presence>
    </If>
  );
}
