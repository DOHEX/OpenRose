import { signal, Text, View } from "nsh";
import { Button, DropdownMenu, DropdownMenuItem, Icon as MiuixIcon, Tab, TabRow } from "nsh-miuix";

export interface ChoiceOption<V extends string | number> {
  value: V;
  label: string;
}

/** One choice among the model's options: a Miuix `TabRow` for up to four options, a Miuix `DropdownMenu` for more. */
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
          placement="bottom"
          align="start"
          open={props.disabled ? false : open()}
          onOpenChange={({ open: next }) => open.set(props.disabled ? false : next)}
          trigger={
            <Button
              variant="default"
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
        variant="contour"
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
