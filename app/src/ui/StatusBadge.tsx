import { Text, View } from "nsh";
import { Badge, ThemeScope } from "nsh-miuix";
import { alpha, colors, type Tone } from "../app/theme";

export type BadgeVariant = "default" | "outline";

/** Miuix pill status badge backed by `nsh-miuix` `Badge` for all filled tones, with an outline pill fallback. */
export function StatusBadge(props: {
  tone?: Tone;
  variant?: BadgeVariant;
  size?: "sm" | "md";
  testID?: string;
  children: string;
}) {
  const tone = () => props.tone ?? "neutral";
  if (props.variant === "outline") {
    return (
      <View
        testID={props.testID}
        class="h-4 flex-row items-center justify-center rounded-full border border-border bg-transparent px-1.5"
      >
        <Text class="text-[11px] font-bold text-muted-foreground">{props.children}</Text>
      </View>
    );
  }
  const variant = () => {
    switch (tone()) {
      case "destructive":
        return "destructive" as const;
      case "neutral":
        return "secondary" as const;
      default:
        return "default" as const;
    }
  };
  const tokens = () => {
    if (tone() === "success") {
      return {
        "badge-default": alpha(colors.success, 0.15),
        "badge-default-foreground": colors.success,
      };
    }
    if (tone() === "warning") {
      return {
        "badge-default": alpha(colors.warning, 0.15),
        "badge-default-foreground": colors.warning,
      };
    }
    return undefined;
  };
  return (
    <ThemeScope tokens={tokens()}>
      <Badge testID={props.testID} variant={variant()} text={props.children} />
    </ThemeScope>
  );
}
