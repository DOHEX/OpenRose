// Desktop shell integration (Linux / macOS / Windows):
// - System tray icon with quick handoff claim, live status, open window, and quit.
// - Explicit quit mode while handoff has paired peers so closing the window leaves the
//   tray and handoff node running in the background.
// - System notifications for handoff outcomes ("已从 X 切到本机", etc.).
import { cleanup, effect, Notifications, type Signal } from "nsh";
import { Application, isAvailable as isDesktopAvailable, Tray, Window, type MenuItem } from "nsh/desktop";
import { t } from "nsh/i18n";
import { Headphones } from "nsh-icon-lucide";
import type { Snapshot } from "openrose";
import { formatHandoffEvent, handoffHeadphoneName } from "./rose/handoff";
import { handoffClaim, handoffClaiming, model, state, synced } from "./rose/store";

function batterySummary(snap: Snapshot): string | null {
  const b = snap.values.battery;
  if (!b) return null;
  const parts: string[] = [];
  if (b.left?.percent != null) parts.push(t("tray.left", { percent: b.left.percent }));
  if (b.right?.percent != null) parts.push(t("tray.right", { percent: b.right.percent }));
  if (b.case?.percent != null) parts.push(t("tray.case", { percent: b.case.percent }));
  return parts.length > 0 ? parts.join(" · ") : null;
}

/** Wires the desktop tray, close-to-tray lifecycle, and handoff notifications. No-op off desktops. */
export function initDesktop(windowOpen: Signal<boolean>) {
  if (!isDesktopAvailable) return;

  const showWindow = () => {
    const existing = Window.get("main");
    if (existing) existing.focus();
    else windowOpen.set(true);
  };

  const stopReopen = Application.on("reopen", showWindow);
  cleanup(() => {
    stopReopen();
    Tray.set(null);
  });

  // Seed from the first synced snapshot so opening the app never replays a prior handoff notice.
  let seeded = false;
  let notifiedSeq = 0;

  effect(() => {
    const ready = synced();
    const snap = state();
    const h = snap.handoff;
    const hasPeers = h != null && !h.error && h.peers.length > 0;
    Application.setQuitMode(hasPeers ? "explicit" : "platform");

    const connectedName = snap.link === "connected" ? (model()?.displayName ?? snap.modelKey ?? null) : null;
    const battery = connectedName ? batterySummary(snap) : null;
    const hpName = handoffHeadphoneName(h);
    const claimable = hasPeers && h.headphone != null;

    const statusLine = connectedName ? (battery ? `${connectedName} · ${battery}` : connectedName) : null;
    const tooltip = statusLine ?? (hpName && hasPeers ? `${t("app.name")} · ${hpName}` : t("app.name"));

    const menu: (MenuItem | false)[] = [
      statusLine != null && { label: statusLine, disabled: true },
      claimable && {
        label: hpName ? t("tray.claimNamed", { name: hpName }) : t("handoff.claim"),
        disabled: handoffClaiming(),
        onSelect: () => void handoffClaim(),
      },
      (statusLine != null || claimable) && { type: "separator" as const },
      { label: t("tray.open"), onSelect: showWindow },
      { label: t("tray.quit"), onSelect: () => Application.quit() },
    ];

    Tray.set({
      icon: Headphones,
      tooltip,
      menu,
      onClick: showWindow,
    });

    const last = h?.last;
    if (!seeded) {
      if (ready) {
        notifiedSeq = last?.seq ?? 0;
        seeded = true;
      }
      return;
    }
    if (last && last.seq > notifiedSeq) {
      notifiedSeq = last.seq;
      const title = hpName ?? connectedName ?? t("app.name");
      const body = formatHandoffEvent(last);
      void Notifications.show({ id: "handoff", title, body, silent: true }).catch(() => {});
    }
  });
}
