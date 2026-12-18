import { t } from "nsh/i18n";
import type { HandoffEventView, HandoffView, ModelView, PeerView, Snapshot, ValuesView } from "openrose";
import { modelFor } from "./model";

let queuedPairCode: string | null = null;
let pairCodeListener: ((code: string) => void) | null = null;

/** Hands a pairing code from a URL scheme or scanner to `HandoffPairPage` (queued until it mounts). */
export function deliverPairCode(code: string) {
  if (pairCodeListener) {
    pairCodeListener(code);
  } else {
    queuedPairCode = code;
  }
}

/** Subscribes `HandoffPairPage` to delivered pairing codes, flushing any code queued before mount. */
export function onPairCode(listener: (code: string) => void): () => void {
  pairCodeListener = listener;
  const queued = queuedPairCode;
  if (queued !== null) {
    queuedPairCode = null;
    listener(queued);
  }
  return () => {
    if (pairCodeListener === listener) pairCodeListener = null;
  };
}
/** Display name of the headphone remembered for handoff, or null before one is known. */
export function handoffHeadphoneName(handoff: HandoffView | null | undefined): string | null {
  const hp = handoff?.headphone;
  if (!hp) return null;
  return modelFor(hp.modelKey)?.displayName ?? hp.modelKey;
}

/** True when handoff is running with at least one peer and a remembered headphone not currently connected here. */
export function canClaimHandoff(snap: Snapshot): boolean {
  const h = snap.handoff;
  if (!h || h.error || !h.headphone || h.peers.length === 0) return false;
  const connectedHere =
    snap.address === h.headphone.address && (snap.link === "connecting" || snap.link === "connected");
  return !connectedHere;
}

/** Where the handoff headphone is now, for the line under its name: this device, another device, or none. */
export function handoffHolderLine(handoff: HandoffView): string {
  const hp = handoff.headphone;
  if (hp?.heldHere) return t("handoff.holderHere");
  if (hp?.holder) return t("handoff.holderPeer", { peer: hp.holder });
  if (hp?.holderOffline) return t("handoff.holderOffline", { peer: hp.holderOffline });
  return t("handoff.holderNone");
}

/** The battery of the remote headphone in one line: each slot the model reports, as "left 100% · right 98%". Empty until it reported. */
export function batterySummary(values: ValuesView, model: ModelView | null): string {
  const battery = values.battery;
  if (!battery || !model) return "";
  return model.batterySlots
    .flatMap((slot) => {
      const percent = battery[slot]?.percent;
      if (percent == null) return [];
      const label = model.singleBattery ? t("battery.single") : t(`battery.${slot}`);
      return [`${label} ${percent}%`];
    })
    .join(" · ");
}

/** A paired device's state, for the line under its name: offline, online, or online and using the headphone. */
export function peerStatusLine(peer: PeerView, handoff: HandoffView): string {
  if (!peer.online) return t("handoff.peerOffline");
  const headphone = handoffHeadphoneName(handoff);
  if (peer.holding && headphone) return t("handoff.peerUsing", { headphone });
  return t("handoff.peerOnline");
}

/** Localized single-line summary of a handoff event for cards, trays, and desktop notifications. */
export function formatHandoffEvent(event: HandoffEventView): string {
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
