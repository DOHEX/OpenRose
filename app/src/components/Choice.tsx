import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue, Tabs, TabsList, TabsTrigger } from "shadcn-nsh";
import type { IconName } from "../ui";

export interface ChoiceOption<V extends string | number> {
  value: V;
  label: string;
  icon?: IconName;
}

/** One choice among the model's options: a segmented control (`Tabs`) for a few, a `Select` for many. */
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
          value={props.value == null ? null : String(props.value)}
          placeholder={props.placeholder}
          disabled={props.disabled}
          onValueChange={(value) => {
            const picked = props.options.find((o) => String(o.value) === value);
            if (picked) props.onChange(picked.value);
          }}
        >
          <SelectTrigger testID={props.testID} accessibilityLabel={props.accessibilityLabel}>
            <SelectValue placeholder={props.placeholder} />
          </SelectTrigger>
          <SelectContent>
            <Each of={props.options} key={(o) => String(o.value)}>
              {(o) => <SelectItem value={String(o().value)}>{o().label}</SelectItem>}
            </Each>
          </SelectContent>
        </Select>
      }
    >
      <Tabs
        value={props.value == null ? "" : String(props.value)}
        onValueChange={(value) => {
          const picked = props.options.find((o) => String(o.value) === value);
          if (picked) props.onChange(picked.value);
        }}
      >
        <TabsList fill testID={props.testID} accessibilityLabel={props.accessibilityLabel}>
          <Each of={props.options} key={(o) => String(o.value)}>
            {(o) => (
              <TabsTrigger value={String(o().value)} disabled={props.disabled} class="flex-1">
                {o().label}
              </TabsTrigger>
            )}
          </Each>
        </TabsList>
      </Tabs>
    </If>
  );
}
