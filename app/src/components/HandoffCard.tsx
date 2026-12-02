import { createMotion, signal, Text, View } from "nsh";
import { t } from "nsh/i18n";
import type { HandoffEventView } from "openrose";
import { Button, Card, CardContent, CardHeader, CardTitle, Separator } from "shadcn-nsh";
import { modelFor } from "../rose/model";
import { handoffClaim, handoffClaiming, state } from "../rose/store";
import { AppIcon, motion, type IconName, type IconTone } from "../ui";
function eventLook(event: HandoffEventView): { icon: IconName; tone: IconTone } {
  switch (event.kind) {
    case "in":
      return { icon: "circle-check", tone: "success" };
    case "out":
      return { icon: "link", tone: "muted" };
    case "restored":
      return event.ok === false
        ? { icon: "circle-x", tone: "destructive" }
        : { icon: "alert", tone: "warning" };
    case "failed":
      return { icon: "circle-x", tone: "destructive" };
  }
}

function formatEvent(event: HandoffEventView): string {
  const peer = event.peer ?? undefined;
  switch (event.kind) {
    case "in": {
      const hasDuration = event.releaseMs != null || event.connectMs != null;
      const seconds = hasDuration ? (((event.releaseMs ?? 0) + (event.connectMs ?? 0)) / 1000).toFixed(1) : null;
      if (peer && seconds) return t("handoff.inFromDuration", { peer, seconds });
      if (peer) return t("handoff.inFrom", { peer });
      if (seconds) return t("handoff.inDuration", { seconds });
      return t("handoff.in");
    }
    case "out":
      return peer ? t("handoff.outTo", { peer }) : t("handoff.out");
    case "restored":
      return t(event.ok === false ? "handoff.restoredFailed" : "handoff.restoredOk", { peer: peer ?? "" });
    case "failed":
      switch (event.failure) {
        case "busy":
          return peer ? t("handoff.failedBusyPeer", { peer }) : t("handoff.failedBusy");
        case "refused":
          return peer ? t("handoff.failedRefusedPeer", { peer }) : t("handoff.failedRefused");
        case "connect":
          if (peer && event.ok === true) return t("handoff.failedConnectRestored", { peer });
          if (peer && event.ok === false) return t("handoff.failedConnectLost", { peer });
          return t("handoff.failedConnect");
        case "audio":
          return t("handoff.failedAudio");
        default:
          return t("handoff.failedOther");
      }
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
      class="flex-row items-center gap-2"
    >
      <AppIcon name={look().icon} size="sm" tone={look().tone} />
      <Text class="min-w-0 flex-1 text-xs tabular-nums text-muted-foreground">{formatEvent(props.event)}</Text>
    </View>
  );
}

function FallbackError() {
  const enter = createMotion({ enter: motion.enter.rise });
  return (
    <View style={enter.style} testID="handoff-claim-error" role="alert" class="flex-row items-center gap-2">
      <AppIcon name="circle-x" size="sm" tone="destructive" />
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

  const handoff = () => state().handoff ?? null;
  const headphone = () => handoff()?.headphone ?? null;
  const connectedToIt = () => {
    const hp = headphone();
    return hp != null && state().address === hp.address && (state().link === "connecting" || state().link === "connected");
  };
  const visible = () => {
    const h = handoff();
    return h != null && !h.error && h.headphone != null && h.peers.length > 0 && !connectedToIt();
  };
  const headphoneName = () => {
    const hp = headphone();
    if (!hp) return "";
    return modelFor(hp.modelKey)?.displayName ?? hp.modelKey;
  };
  const last = () => handoff()?.last ?? null;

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
      <Card testID="handoff-card">
        <CardHeader>
          <CardTitle>{t("handoff.title")}</CardTitle>
        </CardHeader>
        <CardContent class="gap-3">
          <View class="flex-row items-center gap-3">
            <View class="size-6 items-center justify-center">
              <AppIcon name="headphones" size="md" tone="primary" />
            </View>
            <Text class="min-w-0 flex-1 text-sm font-medium text-foreground">{headphoneName()}</Text>
            <Button
              variant="default"
              size="sm"
              busy={handoffClaiming()}
              testID="handoff-claim"
              onPress={() => void claim()}
            >
              {t("handoff.claim")}
            </Button>
          </View>
          <If when={last() != null || fallbackFailSeq() != null}>
            <Separator />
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
        </CardContent>
      </Card>
    </If>
  );
}
