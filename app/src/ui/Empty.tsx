import { Text, View, type JSX } from "nsh";
import { Icon } from "./Icon";
import type { IconName } from "./icons";

/** An empty or waiting state: what is missing and the next step. */
export function Empty(props: { icon: IconName; title: string; description?: string; testID?: string; children?: JSX.Element }) {
  return (
    <View testID={props.testID} class="items-center gap-4 px-6 py-8">
      <View class="size-12 items-center justify-center rounded-full bg-muted">
        <Icon name={props.icon} size="lg" tone="muted" />
      </View>
      <View class="items-center gap-1">
        <Text role="header" class="text-center text-base font-medium text-foreground">{props.title}</Text>
        <If when={props.description}>
          {(d) => <Text class="text-center text-sm text-muted-foreground">{d()}</Text>}
        </If>
      </View>
      {props.children}
    </View>
  );
}
