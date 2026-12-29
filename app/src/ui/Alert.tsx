import { Text, View, type JSX } from "nsh";
import { Icon } from "nsh-icon";
import { Card } from "nsh-miuix";

export interface AlertProps {
  variant?: "default" | "destructive";
  icon?: string;
  title: string;
  description?: string;
  testID?: string;
  children?: JSX.Element;
}

/** Miuix grouped alert banner for inline notices, errors, and actionable prompts. */
export function Alert(props: AlertProps) {
  const destructive = () => props.variant === "destructive";
  return (
    <Card
      testID={props.testID}
      padded
      class={destructive() ? "bg-error-container" : undefined}
    >
      <View role="alert" class="flex-row items-start gap-3">
        <If when={props.icon}>
          {(icon) => (
            <View class="mt-0.5 size-5 shrink-0 items-center justify-center">
              <Icon icon={icon()} size={20} class={destructive() ? "text-destructive" : "text-primary"} />
            </View>
          )}
        </If>
        <View class="min-w-0 flex-1 gap-1.5">
          <Text class={`text-sm font-semibold ${destructive() ? "text-destructive" : "text-foreground"}`}>
            {props.title}
          </Text>
          <If when={props.description}>
            {(d) => (
              <Text class={`text-xs ${destructive() ? "text-destructive" : "text-muted-foreground"}`}>{d()}</Text>
            )}
          </If>
          <If when={props.children}>
            <View class="gap-2">{props.children}</View>
          </If>
        </View>
      </View>
    </Card>
  );
}
