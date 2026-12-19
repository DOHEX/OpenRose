import { platform, setColorScheme } from "nsh";
import { onOff, oneOf, persisted } from "./persisted";

/** How the app picks light or dark: the system's appearance, or one the user fixed. */
export const colorModes = ["system", "light", "dark"] as const;
export type ColorMode = (typeof colorModes)[number];

/** The look of Android's bottom tab bar (`TabBar`'s `variant`). */
export const tabBarStyles = ["floating", "docked"] as const;
export type TabBarStyle = (typeof tabBarStyles)[number];

/**
 * Whether Android draws the theme's `glass` material (`glassEffect`): from API 33 (Android 13), where AGSL came.
 * Below it `surface("glass")` stays opaque, so the bar keeps its solid fill and the switch is not offered.
 */
export const tabBarBlurAvailable = platform.os === "android" && Number(platform.version) >= 33;

/** The color mode the user picked; the system's by default. */
export const colorMode = persisted<ColorMode>("colorMode", oneOf(colorModes), "system", { apply: setColorScheme });
/** Android's tab bar look; floating by default. */
export const tabBarStyle = persisted<TabBarStyle>("tabBarStyle", oneOf(tabBarStyles), "floating");
/** Whether Android's tab bar is translucent over a blur of the content behind it; on by default. */
export const tabBarBlur = persisted("tabBarBlur", onOff, true);

/** Shows the app in the color mode and tab bar look the user picked last. */
export function initAppearance() {
  void colorMode.load();
  void tabBarStyle.load();
  void tabBarBlur.load();
}

/** Switches the color mode at once and remembers it. */
export const chooseColorMode = colorMode.set;

/** Switches Android's tab bar look and remembers it. */
export const chooseTabBarStyle = tabBarStyle.set;

/** Turns the blur of Android's tab bar on or off and remembers it. */
export const chooseTabBarBlur = tabBarBlur.set;
