import { Slider as BaseSlider } from "nsh/base";
import { wash } from "./motion";

export interface SliderProps {
  value: number;
  min: number;
  max: number;
  step?: number;
  axis?: "horizontal" | "vertical";
  accessibilityLabel: string;
  disabled?: boolean;
  testID?: string;
  /** Called continuously while dragging. */
  onChange?: (value: number) => void;
  /** Called once when the drag or key press ends: the value to send. */
  onChangeEnd?: (value: number) => void;
  class?: string;
}

/** A value along a track. The thumb follows the pointer 1:1; the caller sends on `onChangeEnd`. */
export function Slider(props: SliderProps) {
  const vertical = () => props.axis === "vertical";
  return (
    <BaseSlider
      value={props.value}
      min={props.min}
      max={props.max}
      step={props.step ?? 1}
      axis={props.axis ?? "horizontal"}
      disabled={props.disabled}
      testID={props.testID}
      accessibilityLabel={props.accessibilityLabel}
      onChange={({ value }) => typeof value === "number" && props.onChange?.(value)}
      onChangeEnd={({ value }) => typeof value === "number" && props.onChangeEnd?.(value)}
      class={`${vertical() ? "w-6 items-center" : "h-6 justify-center"} disabled:opacity-50 ${props.class ?? ""}`}
      // The track has room for the thumb at both ends; the indicator spans it, and the range is the filled part.
      trackClass={`${vertical() ? "h-28 w-1.5 py-2" : "h-1.5 w-full px-2"} rounded-full bg-muted`}
      indicatorClass="h-full w-full"
      rangeClass={`${vertical() ? "-mb-2" : "-ml-2"} rounded-full bg-primary`}
      thumbClass={`size-4 rounded-full border border-input bg-thumb shadow-sm focus-visible:ring-2 focus-visible:ring-ring ${wash}`}
    />
  );
}
