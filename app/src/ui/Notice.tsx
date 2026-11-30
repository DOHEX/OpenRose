import { Text, View, type JSX } from "nsh";
import { createMotion } from "nsh";
import { Icon, type IconProps } from "./Icon";
import type { IconName } from "./icons";

export type NoticeVariant = "info" | "warning" | "destructive";

const variants: Record<NoticeVariant, { box: string; icon: IconName; tone: IconProps["tone"] }> = {
  info: { box: "bg-muted", icon: "info", tone: "muted" },
  warning: { box: "bg-warning/10", icon: "alert", tone: "warning" },
  destructive: { box: "bg-destructive/10", icon: "circle-x", tone: "destructive" },
};

/** An inline message for something that needs attention now: a failure, a limit. Not decoration. */
export function Notice(props: {
  variant?: NoticeVariant;
  title: string;
  description?: string;
  testID?: string;
  /** An action (a button) at the end. */
  action?: JSX.Element;
}) {
  const v = () => variants[props.variant ?? "info"];
  const enter = createMotion({ enter: "fadeInDown", duration: 240 });
  return (
    <View
      testID={props.testID}
      role="alert"
      style={enter.style}
      class={`flex-row items-center gap-3 rounded-xl px-4 py-3 ${v().box}`}
    >
      <Icon name={v().icon} size="md" tone={v().tone} />
      <View class="min-w-0 flex-1 gap-0.5">
        <Text class="text-sm font-medium text-foreground">{props.title}</Text>
        <If when={props.description}>
          {(d) => <Text class="text-xs text-muted-foreground">{d()}</Text>}
        </If>
      </View>
      {props.action}
    </View>
  );
}
