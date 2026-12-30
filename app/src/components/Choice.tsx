import { signal, Text, View } from "nsh";
import {
  BasicComponent,
  Button,
  DropdownMenu,
  DropdownMenuItem,
  DropdownPreference,
  Icon as MiuixIcon,
  Tab,
  TabRow,
} from "nsh-miuix";

export interface ChoiceOption<V extends string | number> {
  value: V;
  label: string;
}

/** Inline choice among options: a Miuix `TabRow` for up to four options, a Miuix `DropdownMenu` for more. */
export function Choice<V extends string | number>(props: {
  options: ChoiceOption<V>[];
  value: V | null | undefined;
  accessibilityLabel: string;
  placeholder: string;
  disabled?: boolean;
  testID?: string;
  onChange: (value: V) => void;
}) {
  const open = signal(false);
  const chosenLabel = () =>
    props.value == null
      ? null
      : (props.options.find((o) => String(o.value) === String(props.value))?.label ?? null);

  return (
    <If
      when={props.options.length <= 4}
      else={
        <DropdownMenu
          class="w-full"
          open={props.disabled ? false : open()}
          onOpenChange={({ open: next }) => open.set(props.disabled ? false : next)}
          trigger={
            <Button
              disabled={props.disabled}
              accessibilityLabel={props.accessibilityLabel}
              testID={props.testID}
              class="w-full"
            >
              <View class="w-full flex-row items-center justify-between gap-2">
                <Text
                  class={`min-w-0 flex-1 truncate text-sm ${
                    chosenLabel() ? "text-foreground" : "text-muted-foreground"
                  }`}
                >
                  {chosenLabel() ?? props.placeholder}
                </Text>
                <MiuixIcon name="ChevronsUpDown" size="xs" />
              </View>
            </Button>
          }
        >
          <Each of={props.options} key={(o) => String(o.value)}>
            {(o) => (
              <DropdownMenuItem
                checked={props.value != null && String(props.value) === String(o().value)}
                onSelect={() => props.onChange(o().value)}
              >
                {o().label}
              </DropdownMenuItem>
            )}
          </Each>
        </DropdownMenu>
      }
    >
      <TabRow
        testID={props.testID}
        value={props.value == null ? "" : String(props.value)}
        accessibilityLabel={props.accessibilityLabel}
        onChange={({ value }) => {
          const picked = props.options.find((o) => String(o.value) === value);
          if (picked) props.onChange(picked.value);
        }}
      >
        <Each of={props.options} key={(o) => String(o.value)}>
          {(o) => (
            <Tab value={String(o().value)} disabled={props.disabled}>
              {o().label}
            </Tab>
          )}
        </Each>
      </TabRow>
    </If>
  );
}

/** Flush Miuix preference choice: `DropdownPreference` for >4 options, or `BasicComponent` header + `TabRow` for <=4. */
export function PreferenceChoice<V extends string | number>(props: {
  icon?: string;
  title: string;
  summary?: string;
  options: ChoiceOption<V>[];
  value: V | null | undefined;
  placeholder: string;
  disabled?: boolean;
  rowTestID?: string;
  testID?: string;
  onChange: (value: V) => void;
}) {
  const iconSlot = () =>
    props.icon ? (
      <View class="size-6 items-center justify-center">
        <MiuixIcon name={props.icon} pixelSize={20} class="text-muted-foreground" />
      </View>
    ) : undefined;
  return (
    <View testID={props.rowTestID}>
      <If
        when={props.options.length <= 4}
        else={
          <DropdownPreference
            testID={props.testID}
            title={props.title}
            summary={props.summary}
            items={props.options.map((o) => ({ value: String(o.value), title: o.label }))}
            value={props.value == null ? null : String(props.value)}
            placeholder={props.placeholder}
            disabled={props.disabled}
            accessibilityLabel={props.title}
            startAction={iconSlot()}
            onChange={({ value }) => {
              const picked = props.options.find((o) => String(o.value) === value);
              if (picked) props.onChange(picked.value);
            }}
          />
        }
      >
        <BasicComponent
          interactive={false}
          title={props.title}
          summary={props.summary}
          startAction={iconSlot()}
        />
        <View class="px-4 pb-3.5">
          <Choice
            options={props.options}
            value={props.value}
            accessibilityLabel={props.title}
            placeholder={props.placeholder}
            disabled={props.disabled}
            testID={props.testID}
            onChange={props.onChange}
          />
        </View>
      </If>
    </View>
  );
}
