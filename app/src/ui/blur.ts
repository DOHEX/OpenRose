import type { ViewStyle } from "nsh";
import { alpha, colors, isDark, resolveSurface } from "shadcn-nsh/theme";

/**
 * Frosted backdrop blur for Android's top bar and bottom tab bar: tighter than the theme's `acrylic` (24pt, which
 * averages a whole 56pt bar flat) and lighter in fill so cards, headings and controls beneath read clearly as frosted
 * glass in both light and dark modes while keeping bar titles and icons legible.
 */
const BAR_BLUR = "blur(12px)";

const BAR_FILL_ALPHA = {
  light: 0.46,
  dark: 0.54,
} as const;

/** Frosted chrome fill and blur shared by the top bar and the docked bottom tab bar. */
export function frostedChromeStyle(): Pick<ViewStyle, "backgroundColor" | "backdropFilter"> {
  const base = resolveSurface({ layer: "chrome" }).style.backgroundColor ?? colors.background;
  return {
    backgroundColor: alpha(String(base), isDark() ? BAR_FILL_ALPHA.dark : BAR_FILL_ALPHA.light),
    backdropFilter: BAR_BLUR,
  };
}

/** Frosted floating fill and blur for the floating bottom tab capsule. */
export function frostedFloatingStyle(): Pick<ViewStyle, "backgroundColor" | "backdropFilter"> {
  return {
    backgroundColor: alpha(colors.popover, isDark() ? BAR_FILL_ALPHA.dark : BAR_FILL_ALPHA.light),
    backdropFilter: BAR_BLUR,
  };
}
