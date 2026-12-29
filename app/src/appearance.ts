import { platform, setColorScheme } from "nsh";
import { onOff, oneOf, persisted } from "./persisted";

/** How the app picks light or dark: the system's appearance, or one the user fixed. */
export const colorModes = ["system", "light", "dark"] as const;
export type ColorMode = (typeof colorModes)[number];

/** The look of the compact bottom tab bar (`TabBar`'s `variant`). */
export const tabBarStyles = ["floating", "docked"] as const;
export type TabBarStyle = (typeof tabBarStyles)[number];

/**
 * Whether the host can draw real-time frosted glass behind the floating tab bar. Android only gained AGSL backdrop
 * blur at API 33 (Android 13); below it the bar stays opaque and the blur switch is hidden.
 */
export const tabBarBlurAvailable = platform.os !== "android" || Number(platform.version) >= 33;

/** The color mode the user picked; the system's by default. */
export const colorMode = persisted<ColorMode>("colorMode", oneOf(colorModes), "system", { apply: setColorScheme });
/** The compact bottom tab bar look; floating OS4 capsule by default. */
export const tabBarStyle = persisted<TabBarStyle>("tabBarStyle", oneOf(tabBarStyles), "floating");
/** Whether the floating bottom tab bar wears frosted glass over the content behind it; on by default. */
export const tabBarBlur = persisted("tabBarBlur", onOff, true);

/** Shows the app in the color mode and tab bar look the user picked last. */
export function initAppearance() {
  void colorMode.load();
  void tabBarStyle.load();
  void tabBarBlur.load();
}

/** Switches the color mode at once and remembers it. */
export const chooseColorMode = colorMode.set;

/** Switches the bottom tab bar look and remembers it. */
export const chooseTabBarStyle = tabBarStyle.set;

/** Turns the floating bottom tab bar's frosted glass on or off and remembers it. */
export const chooseTabBarBlur = tabBarBlur.set;
