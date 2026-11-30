import { Text, View, type JSX } from "nsh";
import { Icon, type IconProps } from "./Icon";
import type { IconName } from "./icons";

export type BadgeVariant = "neutral" | "outline" | "success" | "warning" | "destructive" | "primary";

const variants: Record<BadgeVariant, { box: string; text: string; tone: IconProps["tone"] }> = {
  neutral: { box: "bg-muted", text: "text-muted-foreground", tone: "muted" },
  outline: { box: "border border-border", text: "text-muted-foreground", tone: "muted" },
  success: { box: "bg-success/15", text: "text-success", tone: "success" },
  warning: { box: "bg-warning/15", text: "text-warning", tone: "warning" },
  destructive: { box: "bg-destructive/15", text: "text-destructive", tone: "destructive" },
  primary: { box: "bg-primary/15", text: "text-primary", tone: "primary" },
};

export interface BadgeProps {
  variant?: BadgeVariant;
  /** A leading icon: status is never colour alone. */
  icon?: IconName;
  testID?: string;
  /** The short state, count or classification. */
  children?: JSX.Element;
  class?: string;
}

/** A short state or classification. Neutral by default; colour only for a state that carries meaning. */
export function Badge(props: BadgeProps) {
  const v = () => variants[props.variant ?? "neutral"];
  return (
    <View testID={props.testID} class={`flex-row items-center gap-1 rounded-(--radius-sm) px-1.5 py-0.5 ${v().box} ${props.class ?? ""}`}>
      <If when={props.icon}>{(name) => <Icon name={name()} size="xs" tone={v().tone} />}</If>
      <Text class={`text-xs font-medium ${v().text}`}>{props.children}</Text>
    </View>
  );
}
