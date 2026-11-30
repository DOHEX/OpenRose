import { createMotion, View } from "nsh";

/** A placeholder of the shape that is loading; it breathes slowly and rests under reduced motion. */
export function Skeleton(props: { class?: string }) {
  const pulse = createMotion({ enter: "glow" });
  return <View style={pulse.style} accessibilityElementsHidden class={`rounded-(--radius) bg-muted ${props.class ?? ""}`} />;
}
