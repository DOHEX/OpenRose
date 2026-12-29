import { createMotion, signal, Text, View } from "nsh";
import { t } from "nsh/i18n";
import { ArrowPreference, BasicComponent, Button, HorizontalDivider, Icon } from "nsh-miuix";
import type { HandoffEventView } from "openrose";
import { named } from "../app/i18n";
import { pushDevice } from "../app/nav";
import { batterySummary, canClaimHandoff, formatHandoffEvent, handoffHeadphoneName, handoffHolderLine } from "../rose/handoff";
import { remoteSource, SourceContext } from "../rose/source";
import { handoffClaim, handoffClaiming, remote, state } from "../rose/store";
import { motion, Section } from "../ui";
import { Choice } from "./Choice";
import { WriteBadge, WriteStatus } from "./WriteStatus";

function eventLook(event: HandoffEventView): { icon: string; tone: string } {
  switch (event.kind) {
    case "in":
      return { icon: "CheckmarkWithCircleBottom", tone: "text-success" };
    case "out":
      return { icon: "BluetoothTransfer", tone: "text-muted-foreground" };
    case "restored":
      return event.ok === false
        ? { icon: "CloseSetCircleBottom", tone: "text-destructive" }
        : { icon: "Error1", tone: "text-warning" };
    case "failed":
      return { icon: "CloseSetCircleBottom", tone: "text-destructive" };
  }
}

function LastMove(props: { event: HandoffEventView }) {
  const enter = createMotion({ enter: motion.enter.rise });
  const look = () => eventLook(props.event);
  return (
    <View
      style={enter.style}
      testID={`handoff-last-${props.event.kind}`}
      role={props.event.kind === "failed" || (props.event.kind === "restored" && props.event.ok === false) ? "alert" : "text"}
      class="flex-row items-center gap-2 px-4 py-3"
    >
      <Icon name={look().icon} pixelSize={16} class={look().tone} />
      <Text class="min-w-0 flex-1 text-xs tabular-nums text-muted-foreground">{formatHandoffEvent(props.event)}</Text>
    </View>
  );
}

function RemoteGlance() {
  const src = remoteSource;
  const mode = src.reported("noiseMode");
  const summary = () => batterySummary(src.values(), src.model());
  return (
    <SourceContext.Provider value={src}>
      <HorizontalDivider />
      <ArrowPreference
        testID="handoff-remote"
        title={t("remote.open")}
        summary={summary()}
        onPress={() => pushDevice({ id: "remote" })}
      />
      <If when={(src.model()?.noiseModes.length ?? 0) > 0 && mode() != null}>
        <View class="gap-2 px-4 pb-3.5 pt-1" testID="handoff-remote-noise">
          <View class="flex-row items-center justify-between gap-2">
            <Text class="text-xs text-muted-foreground">{t("noise.mode")}</Text>
            <WriteBadge cap="noiseMode" />
          </View>
          <Choice
            options={(src.model()?.noiseModes ?? []).map((value) => ({ value, label: named("noise", value) }))}
            value={mode() ?? null}
            accessibilityLabel={t("noise.mode")}
            placeholder={t("choice.placeholder")}
            disabled={!src.canWrite()}
            testID="handoff-remote-noise-mode"
            onChange={(value) => void src.write({ kind: "setNoiseMode", mode: value })}
          />
        </View>
        <WriteStatus cap="noiseMode" />
      </If>
    </SourceContext.Provider>
  );
}

function FallbackError() {
  const enter = createMotion({ enter: motion.enter.rise });
  return (
    <View style={enter.style} testID="handoff-claim-error" role="alert" class="flex-row items-center gap-2 px-4 py-3">
      <Icon name="CloseSetCircleBottom" pixelSize={16} class="text-destructive" />
      <Text class="min-w-0 flex-1 text-xs text-muted-foreground">{t("handoff.failedOther")}</Text>
    </View>
  );
}

/**
 * The handoff card at the top of the scan list: brings the remembered headphone to this device when paired
 * devices exist and this device is not already connected to it.
 */
export function HandoffCard() {
  const fallbackFailSeq = signal<number | null>(null);
  let localSeq = 0;

  const visible = () => canClaimHandoff(state());
  const headphoneName = () => handoffHeadphoneName(state().handoff) ?? "";
  const last = () => state().handoff?.last ?? null;

  const claim = async () => {
    fallbackFailSeq.set(null);
    const seqBefore = last()?.seq ?? null;
    const err = await handoffClaim();
    if (err && (last()?.seq ?? null) === seqBefore) {
      fallbackFailSeq.set(++localSeq);
    }
  };

  return (
    <If when={visible()}>
      <Section title={t("handoff.title")} testID="handoff-card" sharedBounds="handoff-remote">
        <BasicComponent
          interactive={false}
          title={headphoneName()}
          summary={state().handoff ? handoffHolderLine(state().handoff!) : ""}
          startAction={
            <View sharedElement="handoff-remote-icon" class="size-6 items-center justify-center">
              <Icon name="BluetoothHeadphones" pixelSize={20} class="text-primary" />
            </View>
          }
          endAction={
            <Button
              variant="primary"
              size="sm"
              loading={handoffClaiming()}
              testID="handoff-claim"
              onPress={() => void claim()}
            >
              {t("handoff.claim")}
            </Button>
          }
        />
        <If when={remote()}>
          <RemoteGlance />
        </If>
        <If when={last() != null || fallbackFailSeq() != null}>
          <HorizontalDivider />
        </If>
        <If
          when={fallbackFailSeq() != null}
          else={
            <Each of={last() ? [last()!] : []} key={(e) => e.seq}>
              {(event) => <LastMove event={event()} />}
            </Each>
          }
        >
          <Each of={[fallbackFailSeq()!]} key={(n) => n}>
            {() => <FallbackError />}
          </Each>
        </If>
      </Section>
    </If>
  );
}
