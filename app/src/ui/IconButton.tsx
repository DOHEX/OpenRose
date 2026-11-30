import { Button as BaseButton } from "nsh/base";
import { feedback, press } from "./motion";
import { Icon } from "./Icon";
import type { IconName } from "./icons";
import type { ButtonSize, ButtonVariant } from "./Button";

const boxes: Record<ButtonSize, string> = {
  sm: "size-6 pointer-coarse:size-11",
  md: "size-8 pointer-coarse:size-11",
  lg: "size-10 pointer-coarse:size-12",
};
const variants: Partial<Record<ButtonVariant, string>> = {
  ghost: "bg-transparent hover:bg-muted active:bg-accent",
  secondary: "bg-muted hover:bg-accent active:bg-accent",
  outline: "border border-input hover:bg-muted active:bg-accent",
};

export interface IconButtonProps {
  icon: IconName;
  /** Required: an icon-only control has no text for screen readers. */
  accessibilityLabel: string;
  variant?: "ghost" | "secondary" | "outline";
  size?: ButtonSize;
  disabled?: boolean;
  testID?: string;
  onPress?: () => void;
  class?: string;
}

/** A square icon-only button of the control height. */
export function IconButton(props: IconButtonProps) {
  return (
    <BaseButton
      onPress={props.onPress}
      disabled={props.disabled}
      accessibilityLabel={props.accessibilityLabel}
      testID={props.testID}
      class={`items-center justify-center rounded-(--radius) ${feedback} ${press.icon} focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-50 ${variants[props.variant ?? "ghost"]} ${boxes[props.size ?? "md"]} ${props.class ?? ""}`}
    >
      <Icon name={props.icon} size={props.size === "lg" ? "md" : "sm"} tone="foreground" />
    </BaseButton>
  );
}
