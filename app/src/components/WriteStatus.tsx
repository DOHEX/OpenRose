import { cleanup, createMotion, signal, Text, View, type JSX } from "nsh";
import { t } from "nsh/i18n";
import { AnimatedCheckmark, Button, Icon, IconButton, ProgressIndicator } from "nsh-miuix";
import { Presence } from "nsh-presence";
import type { Cap } from "openrose";
import { chooseProblemPrompt, offersReport, problemPromptOn, refusedInCase, report, settleReport } from "../state/report";
import { useSource, type Source } from "../rose/source";
import type { ShownReport } from "../rose/store";
import { motion } from "../ui";

type ProblemResult = Exclude<ShownReport["result"], "confirmed">;

const problems: Record<ProblemResult, { icon: string; tone: string; surface: string }> = {
  mismatch: { icon: "CloseSetCircleBottom", tone: "text-destructive", surface: "bg-error-container" },
  unconfirmed: { icon: "Error1", tone: "text-warning", surface: "bg-warning/10" },
  invalid: { icon: "CloseSetCircleBottom", tone: "text-destructive", surface: "bg-error-container" },
  firmware: { icon: "Error1", tone: "text-warning", surface: "bg-warning/10" },
  transport: { icon: "CloseSetCircleBottom", tone: "text-destructive", surface: "bg-error-container" },
  closed: { icon: "CloseSetCircleBottom", tone: "text-destructive", surface: "bg-error-container" },
  switching: { icon: "Error1", tone: "text-warning", surface: "bg-warning/10" },
  offline: { icon: "CloseSetCircleBottom", tone: "text-destructive", surface: "bg-error-container" },
  outdated: { icon: "Error1", tone: "text-warning", surface: "bg-warning/10" },
};

function isPendingWrite(src: Source, cap: Cap): boolean {
  const entry = src.writeOf(cap);
  return entry ? !(entry.phase === "done" && entry.report) : src.isPending(cap);
}

function activeReport(src: Source, cap: Cap): ShownReport | null {
  const entry = src.writeOf(cap);
  return entry?.phase === "done" && entry.report ? (entry.report as ShownReport) : null;
}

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

function SwappedMark(props: { testID?: string; accessibilityLabel?: string; children: JSX.Element }) {
  const enter = createMotion({ enter: motion.enter.swap });
  return (
    <View
      testID={props.testID}
      accessibilityLabel={props.accessibilityLabel}
      role={props.accessibilityLabel ? "status" : undefined}
      style={motion.calm() ? undefined : enter.style}
      class="size-5 items-center justify-center"
    >
      {props.children}
    </View>
  );
}

function ConfirmedRing() {
  const drawn = signal(motion.calm());
  if (!motion.calm()) {
    const timer = setTimeout(() => drawn.set(true), 16);
    cleanup(() => clearTimeout(timer));
  }
  return (
    <View class="size-5 items-center justify-center rounded-full border-2 border-success bg-success/12">
      <AnimatedCheckmark checked={drawn()} size={14} strokeWidth={1.8} class="text-success" />
    </View>
  );
}

/**
 * Compact 20×20 inline write indicator (`pending` orbiting ring or `confirmed` green checkmark ring) for
 * surfaces without a leading preference icon slot (e.g. remote quick controls).
 */
export function WriteBadge(props: { cap: Cap }) {
  const src = useSource();
  const phase = (): "pending" | "confirmed" | "idle" => {
    if (isPendingWrite(src, props.cap)) return "pending";
    return activeReport(src, props.cap)?.result === "confirmed" ? "confirmed" : "idle";
  };
  return (
    <View class="size-5 items-center justify-center">
      <If
        when={phase() === "pending"}
        else={
          <If when={phase() === "confirmed"}>
            <SwappedMark testID={`write-${props.cap}-confirmed`} accessibilityLabel={t("write.confirmed")}>
              <ConfirmedRing />
            </SwappedMark>
          </If>
        }
      >
        <SwappedMark testID={`write-${props.cap}-pending`} accessibilityLabel={t("write.pending")}>
          <ProgressIndicator variant="infinite" accessibilityLabel={t("write.pending")} />
        </SwappedMark>
      </If>
    </View>
  );
}

/**
 * Leading 24×24 preference icon slot that morphs in place between the resting setting icon, the 20×20
 * pending progress ring, and the 20×20 confirmed checkmark ring with zero layout shift.
 */
export function SettingIcon(props: { cap: Cap; icon: string }) {
  const src = useSource();
  let hadWrite = false;
  const phase = (): "pending" | "confirmed" | "idle" => {
    if (isPendingWrite(src, props.cap)) {
      hadWrite = true;
      return "pending";
    }
    if (activeReport(src, props.cap)?.result === "confirmed") {
      hadWrite = true;
      return "confirmed";
    }
    return "idle";
  };
  return (
    <View class="size-6 items-center justify-center">
      <If
        when={phase() === "pending"}
        else={
          <If
            when={phase() === "confirmed"}
            else={
              <If
                when={hadWrite}
                else={<Icon name={props.icon} pixelSize={20} class="text-muted-foreground" />}
              >
                <SwappedMark>
                  <Icon name={props.icon} pixelSize={20} class="text-muted-foreground" />
                </SwappedMark>
              </If>
            }
          >
            <SwappedMark testID={`write-${props.cap}-confirmed`} accessibilityLabel={t("write.confirmed")}>
              <ConfirmedRing />
            </SwappedMark>
          </If>
        }
      >
        <SwappedMark testID={`write-${props.cap}-pending`} accessibilityLabel={t("write.pending")}>
          <ProgressIndicator variant="infinite" accessibilityLabel={t("write.pending")} />
        </SwappedMark>
      </If>
    </View>
  );
}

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

function ProblemCallout(props: { cap: Cap; report: ShownReport & { result: ProblemResult }; source: Source; inset: boolean }) {
  const inCase = refusedInCase(props.cap, props.report.result, props.source);
  const look = inCase ? problems.unconfirmed : problems[props.report.result];
  const offered = offersReport(props.cap, props.report.result, props.source);
  return (
    <View class={`${props.inset ? "mx-3 mb-3" : ""} gap-2 rounded-(--radius-md) px-3 py-2.5 ${look.surface}`}>
      <View
        testID={`write-${props.cap}-${props.report.result}`}
        role="alert"
        class="flex-row items-center gap-2"
      >
        <Icon name={look.icon} pixelSize={16} class={`shrink-0 ${look.tone}`} />
        <Text class="min-w-0 flex-1 text-xs text-foreground">
          {inCase ? t("write.noiseModeInCase") : outcomeText(props.report)}
        </Text>
        <IconButton
          icon="Close1"
          size="xs"
          accessibilityLabel={t("write.dismiss")}
          onPress={() => {
            if (offered) settleReport(props.cap, props.source);
            props.source.clearWrite(props.cap);
          }}
        />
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

interface ProblemItem {
  seq: number;
  report: ShownReport & { result: ProblemResult };
}

function activeProblemEntry(src: Source, cap: Cap): ProblemItem | null {
  const entry = src.writeOf(cap);
  if (!entry || entry.phase !== "done" || !entry.report || entry.report.result === "confirmed") return null;
  return { seq: entry.seq, report: entry.report as ShownReport & { result: ProblemResult } };
}

/**
 * Inset callout rendered beneath a setting only when a write did not take (`mismatch`, `unconfirmed`, or a
 * refusal). Pending and confirmed states live in `SettingIcon` / `WriteBadge` with zero layout shift.
 */
export function WriteStatus(props: { cap: Cap; inset?: boolean }) {
  const src = useSource();
  const activeProblem = (): ProblemItem | null =>
    isPendingWrite(src, props.cap) ? null : activeProblemEntry(src, props.cap);
  let lastProblem: ProblemItem | null = null;
  const shownProblem = (): ProblemItem | null => {
    const current = activeProblem();
    if (current) lastProblem = current;
    return current ?? lastProblem;
  };
  return (
    <Presence
      show={activeProblem() != null}
      appear
      style={motion.presence.rise.style}
      startingStyle={motion.presence.rise.startingStyle}
      endingStyle={motion.presence.rise.endingStyle}
    >
      <Each of={shownProblem() ? [shownProblem()!] : []} key={(item) => item.seq}>
        {(item) => (
          <ProblemCallout cap={props.cap} report={item().report} source={src} inset={props.inset !== false} />
        )}
      </Each>
    </Presence>
  );
}
