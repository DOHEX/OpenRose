import { createMotion, View } from "nsh";
import { Icon, type IconProps } from "./Icon";

/** An indeterminate spinner for a wait the app is really in. Rests (a still arc) under reduced motion. */
export function Spinner(props: { size?: IconProps["size"]; tone?: IconProps["tone"]; label?: string }) {
  const spin = createMotion({ enter: "spin" });
  return (
    <View
      style={spin.style}
      role="progressbar"
      accessibilityLabel={props.label ?? "Loading"}
      accessibilityState={{ busy: true }}
    >
      <Icon name="spinner" size={props.size ?? "sm"} tone={props.tone ?? "muted"} />
    </View>
  );
}
