import { computed, horizontalSizeClass, platform, Scroll, signal, View, type JSX } from "nsh";
import { barBlurAvailable } from "../appearance";
import { useTopBarInset } from "./Screen";

const bottomBarSource = signal<{ read: () => number }>({ read: () => 0 });

/**
 * The height of a bar floating over the bottom of the pages (the system tab bar, which covers the bottom safe area),
 * set by the app shell; 0 while none shows.
 */
export const bottomBarInset = computed(() => bottomBarSource().read());

/** Registers the reactive height of the floating bottom bar. */
export function setBottomBarInset(read: () => number) {
  bottomBarSource.set({ read });
}

/**
 * The scrolling body of a screen: one scroll owner, content in a readable column that stays centred in wide windows.
 * The content keeps clear of the side and bottom safe area (cutouts, the gesture bar; zero on desktops), and of a
 * floating bottom bar. With `onRefresh`, pulling it down refreshes; `refreshing` keeps the spinner up.
 */
export function Page(props: {
  testID?: string;
  refreshing?: boolean;
  onRefresh?: () => void;
  children?: JSX.Element;
}) {
  const topInset = useTopBarInset();
  return (
    <Scroll
      testID={props.testID}
      class="flex-1"
      contentInset={barBlurAvailable ? { top: topInset() } : undefined}
      fadingEdgeLength={bottomBarInset() > 0 ? { end: 24 } : undefined}
      refreshing={props.refreshing}
      onRefresh={props.onRefresh}
      contentClass="items-center pt-4"
      contentStyle={{
        ...sideInsets(),
        paddingBottom: bottomBarInset() > 0 ? bottomBarInset() + 32 : "calc(env(safe-area-inset-bottom) + 32px)",
      }}
    >
      <View class="w-full max-w-xl gap-5">{props.children}</View>
    </Scroll>
  );
}

/**
 * `px-4`, plus the side safe area. Beside the sidebar (regular widths off iOS) the leading inset is the sidebar's: the
 * window-wide `env(safe-area-inset-left)` would pad the detail column by a cutout it does not touch.
 */
const sideInsets = () =>
  platform.os !== "ios" && horizontalSizeClass() === "regular"
    ? ({ paddingLeft: 16, paddingRight: "calc(env(safe-area-inset-right) + 16px)" } as const)
    : ({
        paddingLeft: "calc(env(safe-area-inset-left) + 16px)",
        paddingRight: "calc(env(safe-area-inset-right) + 16px)",
      } as const);
