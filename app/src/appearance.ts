import { setColorScheme, signal, Storage } from "nsh";

/** How the app picks light or dark: the system's appearance, or one the user fixed. */
export const colorModes = ["system", "light", "dark"] as const;
export type ColorMode = (typeof colorModes)[number];

/** The look of Android's bottom tab bar (`TabBar`'s `variant`). */
export const tabBarStyles = ["floating", "docked"] as const;
export type TabBarStyle = (typeof tabBarStyles)[number];

const MODE = "colorMode";
const BAR = "tabBarStyle";
let modeRev = 0;
let barRev = 0;

/** The color mode the user picked; the system's by default. */
export const colorMode = signal<ColorMode>("system");
/** Android's tab bar look; floating by default. */
export const tabBarStyle = signal<TabBarStyle>("floating");

/** Shows the app in the color mode and tab bar look the user picked last. */
export function initAppearance() {
  const mRev = modeRev;
  const bRev = barRev;
  void Promise.all([Storage.getItem(MODE), Storage.getItem(BAR)])
    .then(([mode, bar]) => {
      if (modeRev === mRev) {
        const saved = colorModes.find((m) => m === mode) ?? "system";
        colorMode.set(saved);
        setColorScheme(saved);
      }
      if (barRev === bRev) tabBarStyle.set(tabBarStyles.find((s) => s === bar) ?? "floating");
    })
    .catch(() => {});
}

/** Switches the color mode at once and remembers it. */
export function chooseColorMode(mode: ColorMode) {
  modeRev += 1;
  colorMode.set(mode);
  setColorScheme(mode);
  void Storage.setItem(MODE, mode).catch(() => {});
}

/** Switches Android's tab bar look and remembers it. */
export function chooseTabBarStyle(style: TabBarStyle) {
  barRev += 1;
  tabBarStyle.set(style);
  void Storage.setItem(BAR, style).catch(() => {});
}
