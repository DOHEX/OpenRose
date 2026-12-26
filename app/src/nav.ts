import { batch, cleanup, signal, untracked, type Accessor } from "nsh";
import { createNavStack } from "shadcn-nsh";
import { onSnapshot, state } from "./rose/store";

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
  | { id: "find" }
  | { id: "remote" }
  | { id: "hyperos" };

export type DiagnosticsRoute = { id: "root" } | { id: "log" };
export type SettingsRoute = { id: "root" } | { id: "pair" } | { id: "scanPair" } | { id: "about" };

const currentTab = signal<Tab>("device");
const showingDeviceSignal = signal<boolean>(state().link === "connecting" || state().link === "connected");

export const deviceStack = createNavStack<DeviceRoute>([{ id: "root" }]);
export const diagnosticsStack = createNavStack<DiagnosticsRoute>([{ id: "root" }]);
export const settingsStack = createNavStack<SettingsRoute>([{ id: "root" }]);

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
 * Call once inside `mount()` so the subscription lives inside the app's reactive root.
 */
export function followNav() {
  let prevLink = untracked(state).link;
  cleanup(
    onSnapshot((next) => {
      const link = next.link;
      if (link === prevLink) return;
      prevLink = link;
      batch(() => {
        if (link === "idle") {
          showingDeviceSignal.set(false);
          deviceStack.popToRoot();
        } else if (link === "connecting" || link === "connected") {
          if (!untracked(showingDeviceSignal)) showingDeviceSignal.set(true);
          const remotePage = untracked(deviceStack.routes).find((route) => route.id === "remote");
          if (remotePage) deviceStack.remove(remotePage);
        }
      });
    }),
  );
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

/** Pushes the Diagnostics log subpage without stacking a duplicate if already open. */
export function pushDiagnosticsLog() {
  currentTab.set("diagnostics");
  if (diagnosticsStack.routes().at(-1)?.id !== "log") diagnosticsStack.push({ id: "log" });
}

/** Opens the Settings → Add device screen without stacking a duplicate if already there. */
export function openPair() {
  currentTab.set("settings");
  if (settingsStack.routes().at(-1)?.id !== "pair") settingsStack.push({ id: "pair" });
}

/** Opens the pairing-code scanner over Add device. */
export function openScanPair() {
  currentTab.set("settings");
  if (settingsStack.routes().at(-1)?.id !== "scanPair") settingsStack.push({ id: "scanPair" });
}

/** Leaves the pairing-code scanner, back to the page below it. */
export function closeScanPair() {
  if (settingsStack.routes().at(-1)?.id === "scanPair") settingsStack.pop();
}
