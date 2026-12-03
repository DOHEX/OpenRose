import { effect, signal, untracked, type Accessor } from "nsh";
import { createNavStack } from "shadcn-nsh";
import { state } from "./rose/store";

/** The three top-level tabs. */
export type Tab = "device" | "diagnostics" | "settings";
export const tabs: readonly Tab[] = ["device", "diagnostics", "settings"];

/** Routes inside the Device tab's NavStack. */
export type DeviceRoute =
  | { id: "root" }
  | { id: "devices" }
  | { id: "touch" }
  | { id: "sound" }
  | { id: "wear" }
  | { id: "find" };

export type DiagnosticsRoute = { id: "root" };
export type SettingsRoute = { id: "root" } | { id: "pair" } | { id: "about" };
/** The sidebar column's one page, beside the active tab's stack at regular widths. */
export type SidebarRoute = { id: "root" };

const currentTab = signal<Tab>("device");
// A surface opened onto an already-running session starts on the connected device home.
const showingDeviceSignal = signal<boolean>(state().link === "connecting" || state().link === "connected");

export const deviceStack = createNavStack<DeviceRoute>([{ id: "root" }]);
export const diagnosticsStack = createNavStack<DiagnosticsRoute>([{ id: "root" }]);
export const settingsStack = createNavStack<SettingsRoute>([{ id: "root" }]);
export const sidebarStack = createNavStack<SidebarRoute>([{ id: "root" }]);

/** Active top-level tab. */
export const activeTab: Accessor<Tab> = () => currentTab();

/** Whether the Device root currently shows the active device rather than the scan list. */
export const showingDevice: Accessor<boolean> = () => showingDeviceSignal();

/** Depth of the active tab's navigation stack. */
export function activeStackDepth(): number {
  switch (currentTab()) {
    case "device":
      return deviceStack.routes().length;
    case "diagnostics":
      return diagnosticsStack.routes().length;
    case "settings":
      return settingsStack.routes().length;
  }
}

/**
 * Synchronizes navigation with the Rust session link state.
 * Call once inside `mount()` so the effect lives inside the app's reactive root.
 */
export function followNav() {
  let prevLink = state().link;
  effect(() => {
    const link = state().link;
    if (link === prevLink) return;
    prevLink = link;
    if (link === "idle") {
      showingDeviceSignal.set(false);
      deviceStack.popToRoot();
    } else if ((link === "connecting" || link === "connected") && !untracked(showingDeviceSignal)) {
      showingDeviceSignal.set(true);
    }
  });
}

/** Switches to a top-level tab, or pops its stack back to root if already active. */
export function selectTab(tab: Tab) {
  if (currentTab() === tab) {
    switch (tab) {
      case "device":
        deviceStack.popToRoot();
        break;
      case "diagnostics":
        diagnosticsStack.popToRoot();
        break;
      case "settings":
        settingsStack.popToRoot();
        break;
    }
    return;
  }
  currentTab.set(tab);
}

/** Opens the Diagnostics tab. */
export function openDiagnostics() {
  selectTab("diagnostics");
}

/** Shows the connected device at the root of the Device tab. */
export function openDevice() {
  showingDeviceSignal.set(true);
  currentTab.set("device");
  deviceStack.popToRoot();
}

/** Returns the Device tab root to the scan list and clears any pushed subpages. */
export function leaveDevice() {
  showingDeviceSignal.set(false);
  deviceStack.popToRoot();
}

/** Pushes a level-2 page onto the Device tab's stack. */
export function pushDevice(route: Exclude<DeviceRoute, { id: "root" }>) {
  currentTab.set("device");
  deviceStack.push(route);
}

/** Pushes a level-2 page onto the Settings tab's stack. */
export function pushSettings(route: Exclude<SettingsRoute, { id: "root" }>) {
  currentTab.set("settings");
  settingsStack.push(route);
}

/** Opens the Settings → Add device screen without stacking a duplicate if already there. */
export function openPair() {
  currentTab.set("settings");
  if (settingsStack.routes().at(-1)?.id !== "pair") settingsStack.push({ id: "pair" });
}
