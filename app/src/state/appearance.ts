import { platform, setColorScheme } from "nsh";
import { onOff, oneOf, persisted } from "./persisted";

/** How the app picks light or dark: the system's appearance, or one the user fixed. */
export const colorModes = ["system", "light", "dark"] as const;
export type ColorMode = (typeof colorModes)[number];

/** The look of the compact bottom tab bar (`TabBar`'s `variant`). */
export const tabBarStyles = ["floating", "docked"] as const;
export type TabBarStyle = (typeof tabBarStyles)[number];

/**
 * Whether the host can draw real-time backdrop blur (`backdrop_filters`). Android gained AGSL backdrop blur at API 33
 * (Android 13), and `nsh-platform-linux` does not implement `backdrop_filters`; where unavailable the app stays opaque
 * (`os3`) and the blur switch is hidden.
 */
export const blurAvailable =
  platform.os !== "linux" && (platform.os !== "android" || Number(platform.version) >= 33);

/** The color mode the user picked; the system's by default. */
export const colorMode = persisted<ColorMode>("colorMode", oneOf(colorModes), "system", { apply: setColorScheme });
/** The compact bottom tab bar look; floating OS4 capsule by default. */
export const tabBarStyle = persisted<TabBarStyle>("tabBarStyle", oneOf(tabBarStyles), "floating");
/** Whether bars, popups, dialogs, and panels use frosted glass blur; on by default where supported. */
export const blur = persisted("blur", onOff, true);

/** Whether frosted glass blur is currently active on this host. */
export const blurEnabled = () => blurAvailable && blur();

/** Shows the app in the color mode, tab bar look, and blur setting the user picked last. */
export function initAppearance() {
  void colorMode.load();
  void tabBarStyle.load();
  void blur.load();
}

/** Switches the color mode at once and remembers it. */
export const chooseColorMode = colorMode.set;

/** Switches the bottom tab bar look and remembers it. */
export const chooseTabBarStyle = tabBarStyle.set;

/** Turns global frosted glass blur on or off and remembers it. */
export const chooseBlur = blur.set;
