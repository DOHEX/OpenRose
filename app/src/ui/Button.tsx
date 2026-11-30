import { Text, type JSX } from "nsh";
import { Button as BaseButton } from "nsh/base";
import { feedback, press } from "./motion";
import { Icon, type IconProps } from "./Icon";
import type { IconName } from "./icons";
import { Spinner } from "./Spinner";

/** How a button reads in the hierarchy. `primary` is the one default commit of a decision area. */
export type ButtonVariant = "default" | "primary" | "secondary" | "outline" | "ghost" | "danger";
export type ButtonSize = "sm" | "md" | "lg";

const variants: Record<ButtonVariant, { box: string; text: string; tone: IconProps["tone"] }> = {
  default: { box: "bg-secondary hover:bg-accent active:bg-accent", text: "text-secondary-foreground", tone: "foreground" },
  primary: {
    box: "bg-primary hover:bg-primary-hover active:bg-primary-active",
    text: "text-primary-foreground",
    tone: "primary-foreground",
  },
  secondary: { box: "bg-muted hover:bg-accent active:bg-accent", text: "text-foreground", tone: "foreground" },
  outline: { box: "border border-input bg-transparent hover:bg-muted active:bg-accent", text: "text-foreground", tone: "foreground" },
  ghost: { box: "bg-transparent hover:bg-muted active:bg-accent", text: "text-foreground", tone: "foreground" },
  danger: { box: "bg-destructive/10 hover:bg-destructive/20 active:bg-destructive/40", text: "text-destructive", tone: "destructive" },
};

// Size sets height, padding, text, icon and gap together; touch pointers grow to a 44pt target.
const sizes: Record<ButtonSize, { box: string; text: string; icon: IconProps["size"] }> = {
  sm: { box: "min-h-6 gap-1 px-2 pointer-coarse:min-h-11", text: "text-xs", icon: "xs" },
  md: { box: "min-h-8 gap-2 px-3 pointer-coarse:min-h-11", text: "text-sm", icon: "sm" },
  lg: { box: "min-h-10 gap-2 px-4 pointer-coarse:min-h-12", text: "text-base", icon: "md" },
};

export interface ButtonProps {
  variant?: ButtonVariant;
  size?: ButtonSize;
  /** A leading icon. */
  icon?: IconName;
  /** The action is running: dims, shows a spinner, keeps its size, refuses presses. */
  loading?: boolean;
  disabled?: boolean;
  /** What screen readers say, when the content is not enough. */
  accessibilityLabel?: string;
  testID?: string;
  onPress?: () => void;
  /** The label. */
  children?: JSX.Element;
  /** Layout from the caller: width, flex, margin. */
  class?: string;
}

/** The app's text button, on `nsh/base`'s `Button`. */
export function Button(props: ButtonProps) {
  const v = () => variants[props.variant ?? "default"];
  const s = () => sizes[props.size ?? "md"];
  return (
    <BaseButton
      onPress={props.onPress}
      disabled={props.disabled || props.loading}
      busy={props.loading}
      accessibilityLabel={props.accessibilityLabel}
      testID={props.testID}
      class={`flex-row items-center justify-center rounded-(--radius) ${feedback} ${press.control} focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-50 ${v().box} ${s().box} ${props.class ?? ""}`}
    >
      <If when={props.loading} else={props.icon ? <Icon name={props.icon} size={s().icon} tone={v().tone} /> : undefined}>
        <Spinner size={s().icon} tone={v().tone} />
      </If>
      <Text class={`font-medium ${s().text} ${v().text}`}>{props.children}</Text>
    </BaseButton>
  );
}
