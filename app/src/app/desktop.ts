import { cleanup, effect, Notifications, platform, untracked, type Signal } from "nsh";
import { Application, isAvailable as isDesktopAvailable, Tray, Window, type MenuItem, type WindowOptions } from "nsh/desktop";
import { t } from "nsh/i18n";
import { Headphones } from "nsh-icon-lucide";
import type { Snapshot } from "openrose";
import { canClaimHandoff, formatHandoffEvent, handoffHeadphoneName } from "../rose/handoff";
import { handoffClaim, handoffClaiming, model, state, synced } from "../rose/store";
import { toggleTrayPanel } from "../pages/TrayPanel";
import { TITLE_BAR_HEIGHT } from "../ui";

/**
 * The main window, declared on `<Window>` rather than in nsh.json `"window"`: those launch defaults reach only the
 * run's first window, so the window a Dock click reopens after closing would get the system title bar back.
 * On Windows a `controlsOffset` would move the caption buttons instead, so macOS only.
 */
export const mainWindow = {
  id: "main",
  title: "OpenRose",
  defaultSize: { width: 820, height: 640 },
  minSize: { width: 340, height: 480 },
  titleBar: {
    style: "hidden",
    height: TITLE_BAR_HEIGHT,
    controlsOffset: platform.os === "macos" ? { x: 24, y: 19 } : null,
  },
} satisfies WindowOptions;

function batterySummary(snap: Snapshot): string | null {
  const b = snap.values.battery;
  if (!b) return null;
  const parts: string[] = [];
  if (b.left?.percent != null) parts.push(t("tray.left", { percent: b.left.percent }));
  if (b.right?.percent != null) parts.push(t("tray.right", { percent: b.right.percent }));
  if (b.case?.percent != null) parts.push(t("tray.case", { percent: b.case.percent }));
  return parts.length > 0 ? parts.join(" · ") : null;
}

function statusOf(snap: Snapshot, connectedName: string | null): { statusLine: string | null; tooltip: string } {
  const h = snap.handoff;
  const hasPeers = h != null && !h.error && h.peers.length > 0;
  const battery = connectedName ? batterySummary(snap) : null;
  const hpName = handoffHeadphoneName(h);
  const statusLine = connectedName ? (battery ? `${connectedName} · ${battery}` : connectedName) : null;
  const tooltip = statusLine ?? (hpName && hasPeers ? `${t("app.name")} · ${hpName}` : t("app.name"));
  return { statusLine, tooltip };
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

  let seeded = false;
  let notifiedSeq = 0;
  let lastTooltip: string | null = null;

  const refreshTray = () => {
    const snap = untracked(state);
    const connectedName = snap.link === "connected" ? (untracked(model)?.displayName ?? snap.modelKey ?? null) : null;
    const { statusLine, tooltip } = statusOf(snap, connectedName);
    const hpName = handoffHeadphoneName(snap.handoff);
    const claimable = canClaimHandoff(snap);
    const menu: (MenuItem | false)[] = [
      statusLine != null && { label: statusLine, disabled: true },
      claimable && {
        label: hpName ? t("tray.claimNamed", { name: hpName }) : t("handoff.claim"),
        disabled: untracked(handoffClaiming),
        onSelect: () => void handoffClaim(),
      },
      (statusLine != null || claimable) && { type: "separator" as const },
      { label: t("tray.open"), onSelect: showWindow },
      { label: t("tray.quit"), onSelect: () => Application.quit() },
    ];

    lastTooltip = tooltip;
    Tray.set({
      icon: Headphones,
      tooltip,
      menu,
      onClick: ({ bounds }) => toggleTrayPanel(bounds, showWindow),
      onMenuOpen: refreshTray,
    });
  };

  effect(() => {
    const ready = synced();
    const snap = state();
    const h = snap.handoff;
    const hasPeers = h != null && !h.error && h.peers.length > 0;
    Application.setQuitMode(hasPeers ? "explicit" : "platform");

    const connectedName = snap.link === "connected" ? (model()?.displayName ?? snap.modelKey ?? null) : null;
    const { tooltip } = statusOf(snap, connectedName);
    if (tooltip !== lastTooltip) refreshTray();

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
      const title = handoffHeadphoneName(h) ?? connectedName ?? t("app.name");
      const body = formatHandoffEvent(last);
      void Notifications.show({ id: "handoff", title, body, silent: true }).catch(() => {});
    }
  });
}
