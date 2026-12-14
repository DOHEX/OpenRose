import { defineTheme } from "shadcn-nsh/theme";
import apple from "shadcn-nsh/themes/apple";

/**
 * `shadcn-nsh`'s Apple theme on the grouped ground: light pages wear `systemGroupedBackground` (#F2F2F7) under white
 * cards, whose corners (the container radius) round at 16 like the dialogs instead of the inherited 12.
 */
export const theme = defineTheme({
  id: "openrose",
  label: "OpenRose",
  extends: apple.spec,
  tokens: {
    radius: { container: 16 },
    light: { background: "oklch(0.96257 0.00665 286.274)" },
  },
});
