import { platform, setColorScheme, signal, Storage } from "nsh";

/** How the app picks light or dark: the system's appearance, or one the user fixed. */
export const colorModes = ["system", "light", "dark"] as const;
export type ColorMode = (typeof colorModes)[number];

/** The look of Android's bottom tab bar (`TabBar`'s `variant`). */
export const tabBarStyles = ["floating", "docked"] as const;
export type TabBarStyle = (typeof tabBarStyles)[number];

/**
 * Whether Android blurs what is behind a view (`backdropFilter`): from API 31 (Android 12), where `RenderEffect` came.
 * Below it a translucent bar would show the content's edges unblurred, so the bar stays opaque and the switch is not offered.
 */
export const tabBarBlurAvailable = platform.os === "android" && Number(platform.version) >= 31;

const MODE = "colorMode";
const BAR = "tabBarStyle";
const BLUR = "tabBarBlur";
let modeRev = 0;
let barRev = 0;
let blurRev = 0;

/** The color mode the user picked; the system's by default. */
export const colorMode = signal<ColorMode>("system");
/** Android's tab bar look; floating by default. */
export const tabBarStyle = signal<TabBarStyle>("floating");
/** Whether Android's tab bar is translucent over a blur of the content behind it; on by default. */
export const tabBarBlur = signal(true);

/** Shows the app in the color mode and tab bar look the user picked last. */
export function initAppearance() {
  const mRev = modeRev;
  const bRev = barRev;
  const blRev = blurRev;
  void Promise.all([Storage.getItem(MODE), Storage.getItem(BAR), Storage.getItem(BLUR)])
    .then(([mode, bar, blur]) => {
      if (modeRev === mRev) {
        const saved = colorModes.find((m) => m === mode) ?? "system";
        colorMode.set(saved);
        setColorScheme(saved);
      }
      if (barRev === bRev) tabBarStyle.set(tabBarStyles.find((s) => s === bar) ?? "floating");
      if (blurRev === blRev) tabBarBlur.set(blur !== "off");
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

/** Turns the blur of Android's tab bar on or off and remembers it. */
export function chooseTabBarBlur(on: boolean) {
  blurRev += 1;
  tabBarBlur.set(on);
  void Storage.setItem(BLUR, on ? "on" : "off").catch(() => {});
}
