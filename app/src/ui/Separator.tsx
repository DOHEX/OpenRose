import { View } from "nsh";

/** A hairline between groups; drawn once by the boundary's owner. */
export function Separator(props: { orientation?: "horizontal" | "vertical"; class?: string }) {
  return (
    <View
      accessibilityElementsHidden
      class={`${props.orientation === "vertical" ? "w-px self-stretch" : "h-px"} bg-border ${props.class ?? ""}`}
    />
  );
}
