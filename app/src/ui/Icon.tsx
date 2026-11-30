import { Image, token } from "nsh";
import { icons, type IconName } from "./icons";

/** The colour role an icon is tinted with. */
export type IconTone =
  | "foreground"
  | "muted"
  | "primary"
  | "primary-foreground"
  | "destructive"
  | "success"
  | "warning";

const tones = {
  foreground: "foreground",
  muted: "muted-foreground",
  primary: "primary",
  "primary-foreground": "primary-foreground",
  destructive: "destructive",
  success: "success",
  warning: "warning",
} as const;

const sizes = { xs: "size-3.5", sm: "size-4", md: "size-5", lg: "size-6", xl: "size-8" } as const;

export interface IconProps {
  /** Which icon of the family. */
  name: IconName;
  /** The size step; a button's icon is one step below its text line. */
  size?: keyof typeof sizes;
  /** The colour role (default `foreground`). */
  tone?: IconTone;
  /** Extra layout classes from the caller (margin, flex). */
  class?: string;
}

/** An icon of the one SVG family, tinted from a theme token. Decorative: screen readers skip it. */
export function Icon(props: IconProps) {
  return (
    <Image
      src={icons[props.name]}
      class={`${sizes[props.size ?? "md"]} ${props.class ?? ""}`}
      style={{ tintColor: token(tones[props.tone ?? "foreground"]) }}
      accessibilityElementsHidden
      importantForAccessibility="no-hide-descendants"
    />
  );
}
