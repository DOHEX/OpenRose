import { Text, View, type JSX } from "nsh";
import { Icon } from "nsh-miuix";

export interface EmptyProps {
  icon?: string;
  title: string;
  description?: string;
  action?: JSX.Element;
  testID?: string;
}

/** Centered Miuix empty-state block. */
export function Empty(props: EmptyProps) {
  return (
    <View testID={props.testID} class="items-center justify-center gap-3 px-4 py-8">
      <If when={props.icon}>
        {(icon) => (
          <View class="size-12 items-center justify-center rounded-full bg-muted">
            <Icon name={icon()} pixelSize={24} class="text-muted-foreground" />
          </View>
        )}
      </If>
      <View class="items-center gap-1">
        <Text class="text-center text-base font-semibold text-foreground">{props.title}</Text>
        <If when={props.description}>
          {(d) => <Text class="text-center text-xs text-muted-foreground">{d()}</Text>}
        </If>
      </View>
      <If when={props.action}>
        <View class="pt-1">{props.action}</View>
      </If>
    </View>
  );
}
