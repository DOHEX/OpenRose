import { Text, View } from "nsh";
import { Select as BaseSelect } from "nsh/base";
import { Icon } from "./Icon";
import { popupMotion } from "./popup";
import { wash } from "./motion";

export interface SelectOption<V extends string | number> {
  value: V;
  title: string;
  disabled?: boolean;
}

export interface SelectProps<V extends string | number> {
  options: SelectOption<V>[];
  value: V | null | undefined;
  placeholder: string;
  accessibilityLabel: string;
  disabled?: boolean;
  testID?: string;
  onChange?: (value: V) => void;
}

/** A choice among many: a popup as wide as its trigger on desktops, a sheet on phones. */
export function Select<V extends string | number>(props: SelectProps<V>) {
  const items = () => props.options.map((o) => ({ value: String(o.value), title: o.title, disabled: o.disabled }));
  const current = () => props.options.find((o) => o.value === props.value);
  return (
    <BaseSelect
      items={items()}
      value={props.value == null ? null : String(props.value)}
      placeholder={props.placeholder}
      accessibilityLabel={props.accessibilityLabel}
      disabled={props.disabled}
      testID={props.testID}
      onChange={({ value }) => {
        const picked = props.options.find((o) => String(o.value) === value);
        if (picked) props.onChange?.(picked.value);
      }}
      offset={4}
      popupClass={popupMotion.popupClass}
      popupStartingClass={popupMotion.popupStartingClass}
      popupEndingClass={popupMotion.popupEndingClass}
      itemClass="min-h-8 rounded-(--radius-inset) px-3 py-1.5 text-sm text-popover-foreground hover:bg-accent focus:bg-accent selected:font-medium pointer-coarse:min-h-11"
      trigger={
        <View
          class={`min-h-8 flex-row items-center justify-between gap-2 rounded-(--radius) border border-input px-3 hover:bg-muted aria-expanded:bg-muted focus-visible:ring-2 focus-visible:ring-ring pointer-coarse:min-h-11 ${wash}`}
        >
          <Text class={`text-sm ${current() ? "text-foreground" : "text-muted-foreground"}`}>
            {current()?.title ?? props.placeholder}
          </Text>
          <Icon name="chevron-down" size="sm" tone="muted" />
        </View>
      }
    />
  );
}
