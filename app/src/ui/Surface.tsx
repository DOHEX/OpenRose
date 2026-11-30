import { View, type JSX } from "nsh";

export type SurfaceVariant = "card" | "inset" | "plain";

const variants: Record<SurfaceVariant, string> = {
  card: "rounded-xl border border-border bg-card",
  inset: "rounded-xl bg-muted",
  plain: "",
};

/** A grouping surface: a card with a hairline, an inset well, or plain. Rows inside clip to its radius. */
export function Surface(props: { variant?: SurfaceVariant; testID?: string; children?: JSX.Element; class?: string }) {
  return (
    <View testID={props.testID} class={`overflow-hidden ${variants[props.variant ?? "card"]} ${props.class ?? ""}`}>
      {props.children}
    </View>
  );
}
