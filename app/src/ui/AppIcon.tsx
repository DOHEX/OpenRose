import { Image } from "nsh";
import { colors } from "shadcn-nsh/theme";
import { icons, type IconName } from "./icons";

/** The semantic color role an SVG app icon is tinted with. */
export type IconTone =
  | "foreground"
  | "muted"
  | "primary"
  | "primary-foreground"
  | "destructive"
  | "success"
  | "warning";

const sizes = { xs: "size-3.5", sm: "size-4", md: "size-5", lg: "size-6", xl: "size-8" } as const;

function resolveTone(tone: IconTone): string {
  switch (tone) {
    case "muted":
      return colors.mutedForeground;
    case "primary":
      return colors.primary;
    case "primary-foreground":
      return colors.primaryForeground;
    case "destructive":
      return colors.destructive;
    case "success":
      return colors.success;
    case "warning":
      return colors.warning;
    default:
      return colors.foreground;
  }
}

export interface AppIconProps {
  /** Which SVG icon of the app's Lucide asset family. */
  name: IconName;
  /** Size step. */
  size?: keyof typeof sizes;
  /** Semantic color role (default `foreground`). */
  tone?: IconTone;
  /** Extra layout classes (margin, flex). */
  class?: string;
}

/** An icon from the app's SVG asset family, tinted from `shadcn-nsh/theme` tokens. Decorative: screen readers skip it. */
export function AppIcon(props: AppIconProps) {
  return (
    <Image
      src={icons[props.name]}
      class={`${sizes[props.size ?? "md"]} ${props.class ?? ""}`}
      style={{ tintColor: resolveTone(props.tone ?? "foreground") }}
      accessibilityElementsHidden
      importantForAccessibility="no-hide-descendants"
    />
  );
}
