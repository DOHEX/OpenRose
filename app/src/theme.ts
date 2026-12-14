import { defineTheme } from "shadcn-nsh/theme";
import apple from "shadcn-nsh/themes/apple";

/** `shadcn-nsh`'s Apple theme on the grouped ground: light pages wear `systemGroupedBackground` (#F2F2F7) under white cards. */
export const theme = defineTheme({
  id: "openrose",
  label: "OpenRose",
  extends: apple.spec,
  tokens: {
    light: { background: "oklch(0.96257 0.00665 286.274)" },
  },
});
