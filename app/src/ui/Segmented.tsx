import { Text } from "nsh";
import { Tab, Tabs } from "nsh/base";
import { Icon } from "./Icon";
import type { IconName } from "./icons";
import { durationClass, ease, wash } from "./motion";

export interface SegmentedItem<V extends string | number> {
  value: V;
  label: string;
  icon?: IconName;
  disabled?: boolean;
}

export interface SegmentedProps<V extends string | number> {
  items: SegmentedItem<V>[];
  /** The selected value; `null` while the device has not reported one. */
  value: V | null | undefined;
  /** What screen readers call the group. */
  accessibilityLabel: string;
  disabled?: boolean;
  testID?: string;
  onChange?: (value: V) => void;
}

/** One choice among a few, in one silhouette. A single indicator slides to the selection (native). */
export function Segmented<V extends string | number>(props: SegmentedProps<V>) {
  return (
    <Tabs
      accessibilityLabel={props.accessibilityLabel}
      orientation="horizontal"
      testID={props.testID}
      indicatorClass={`inset-y-0.5 rounded-(--radius-inset) bg-background dark:bg-accent shadow-sm ${durationClass.base} ${ease.inOut}`}
      class={`flex-row rounded-(--radius) bg-muted p-0.5 ${props.disabled ? "opacity-50" : ""}`}
    >
      <Each of={props.items} key={(item) => String(item.value)}>
        {(item) => (
          <Tab
            selected={props.value === item().value}
            disabled={props.disabled || item().disabled}
            onPress={() => props.onChange?.(item().value)}
            class={`group min-h-7 flex-1 flex-row items-center justify-center gap-1 rounded-(--radius-inset) px-2 pointer-coarse:min-h-11 hover:bg-accent/50 selected:hover:bg-transparent focus-visible:ring-2 focus-visible:ring-ring ${wash}`}
          >
            <If when={item().icon}>
              {(name) => <Icon name={name()} size="xs" tone={props.value === item().value ? "foreground" : "muted"} />}
            </If>
            <Text class="text-xs font-medium text-muted-foreground group-selected:text-foreground">{item().label}</Text>
          </Tab>
        )}
      </Each>
    </Tabs>
  );
}
