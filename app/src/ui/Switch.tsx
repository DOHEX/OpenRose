import { Switch as BaseSwitch } from "nsh/base";
import { durationClass, ease } from "./motion";

export interface SwitchProps {
  checked: boolean;
  /** What screen readers call the switch (the visible label lives in the row). */
  accessibilityLabel: string;
  disabled?: boolean;
  testID?: string;
  onChange?: (checked: boolean) => void;
}

/** An on/off control: a controlled switch whose thumb slides. */
export function Switch(props: SwitchProps) {
  return (
    <BaseSwitch
      checked={props.checked}
      disabled={props.disabled}
      testID={props.testID}
      accessibilityLabel={props.accessibilityLabel}
      onChange={({ checked }) => props.onChange?.(checked)}
      class="rounded-full focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-50"
      trackClass={`h-5 w-9 justify-center rounded-full bg-input p-0.5 transition-colors ${durationClass.base} ${ease.inOut} checked:bg-primary motion-reduce:transition-none`}
      thumbClass={`size-4 rounded-full bg-thumb shadow-sm transition-transform ${durationClass.base} ${ease.settle} checked:translate-x-4 motion-reduce:transition-none`}
    />
  );
}
