import { Segmented, Select, type IconName } from "../ui";

export interface ChoiceOption<V extends string | number> {
  value: V;
  label: string;
  icon?: IconName;
}

/** One choice among the model's options: a segmented control for a few, a select for many. */
export function Choice<V extends string | number>(props: {
  options: ChoiceOption<V>[];
  value: V | null | undefined;
  accessibilityLabel: string;
  placeholder: string;
  disabled?: boolean;
  testID?: string;
  onChange: (value: V) => void;
}) {
  return (
    <If
      when={props.options.length <= 4}
      else={
        <Select
          options={props.options.map((o) => ({ value: o.value, title: o.label }))}
          value={props.value}
          placeholder={props.placeholder}
          accessibilityLabel={props.accessibilityLabel}
          disabled={props.disabled}
          testID={props.testID}
          onChange={props.onChange}
        />
      }
    >
      <Segmented
        items={props.options}
        value={props.value}
        accessibilityLabel={props.accessibilityLabel}
        disabled={props.disabled}
        testID={props.testID}
        onChange={props.onChange}
      />
    </If>
  );
}
