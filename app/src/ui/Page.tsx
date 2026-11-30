import { Scroll, View, type JSX } from "nsh";

/** The scrolling body of a screen: one scroll owner, content in a readable column that stays centred in wide windows. */
export function Page(props: { testID?: string; children?: JSX.Element }) {
  return (
    <Scroll testID={props.testID} class="flex-1" contentClass="items-center p-4 pb-8">
      <View class="w-full max-w-xl gap-6">{props.children}</View>
    </Scroll>
  );
}
