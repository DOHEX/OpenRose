import { Scroll, View, type JSX } from "nsh";

/**
 * The scrolling body of a screen: one scroll owner, content in a readable column that stays centred in wide windows.
 * The content keeps clear of the side and bottom safe area (cutouts, the gesture bar; zero on desktops).
 */
export function Page(props: { testID?: string; children?: JSX.Element }) {
  return (
    <Scroll testID={props.testID} class="flex-1" contentClass="items-center pt-4" contentStyle={contentInsets}>
      <View class="w-full max-w-xl gap-6">{props.children}</View>
    </Scroll>
  );
}

/** `px-4 pb-8`, plus the safe area. */
const contentInsets = {
  paddingLeft: "calc(env(safe-area-inset-left) + 16px)",
  paddingRight: "calc(env(safe-area-inset-right) + 16px)",
  paddingBottom: "calc(env(safe-area-inset-bottom) + 32px)",
} as const;
