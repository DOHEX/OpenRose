import { View } from "nsh";

/** Rounded Miuix loading placeholder. */
export function Skeleton(props: { class?: string; testID?: string }) {
  return <View testID={props.testID} class={`rounded-(--radius-md) bg-muted ${props.class ?? ""}`} />;
}
