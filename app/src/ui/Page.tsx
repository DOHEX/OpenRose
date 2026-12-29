import { computed, context, signal, View, type JSX } from "nsh";
import { ScrollArea } from "nsh-miuix";

const bottomBarSource = signal<{ read: () => number }>({ read: () => 0 });
const railSource = signal<{ read: () => number }>({ read: () => 0 });
const topCapsuleSource = signal<{ read: () => boolean }>({ read: () => false });

export interface PageInsets {
  topInset: number;
  usesScrollSync: boolean;
}

/** Screen-level header insets provided by `Screen` for descendant `Page` scroll areas. */
export const PageInsetsContext = context<PageInsets>({ topInset: 0, usesScrollSync: false });

/**
 * The height of a bar floating over the bottom of the pages (the system tab bar or floating Miuix tab capsule), set
 * by the app shell; 0 while none shows or when a docked bar sits in normal flow.
 */
export const bottomBarInset = computed(() => bottomBarSource().read());

/** Registers the reactive height of the floating bottom bar. */
export function setBottomBarInset(read: () => number) {
  bottomBarSource.set({ read });
}

/** Leading width occupied by an expanded floating navigation rail; 0 when collapsed or on compact screens. */
export const railInset = computed(() => railSource().read());

/** Registers the reactive leading clearance of the floating navigation rail. */
export function setRailInset(read: () => number) {
  railSource.set({ read });
}

/** Whether the centered desktop/tablet `TopNavigationCapsule` is currently shown. */
export const topCapsuleShown = computed(() => topCapsuleSource().read());

/** Registers whether `TopNavigationCapsule` currently occupies top center. */
export function setTopCapsuleShown(read: () => boolean) {
  topCapsuleSource.set({ read });
}

/**
 * The scrolling body of a screen backed by Miuix `ScrollArea`: smooth wheel gliding, elastic overscroll, boundary
 * haptics, dynamic capsule scrollbar on desktops, native pull-to-refresh, top fading edge under desktop `AppBar`,
 * `topInset` under overlaid mobile `TopAppBar`, safe-area clearance, and bottom fading edge only above floating bars.
 */
export function Page(props: {
  testID?: string;
  refreshing?: boolean;
  onRefresh?: () => void;
  children?: JSX.Element;
}) {
  const insets = PageInsetsContext();
  return (
    <ScrollArea
      class="flex-1"
      emitScroll={false}
      topInset={insets.topInset}
      fadingEdgeStart={insets.topInset > 0 ? 0 : 16}
      fadingEdgeEnd={bottomBarInset() > 0 ? 24 : 0}
      bottomInset={bottomBarInset() > 0 ? bottomBarInset() : 0}
      pullToRefresh={props.onRefresh != null}
      refreshing={props.refreshing}
      onRefresh={props.onRefresh}
    >
      <View
        testID={props.testID}
        class="w-full items-center pt-4"
        style={{
          ...sideInsets(insets.usesScrollSync),
          paddingBottom: 32,
        }}
      >
        <View class="w-full max-w-xl gap-4">{props.children}</View>
      </View>
    </ScrollArea>
  );
}

const sideInsets = (usesScrollSync: boolean) =>
  usesScrollSync
    ? ({ paddingLeft: 16, paddingRight: 16 } as const)
    : railInset() > 0
      ? ({
          paddingLeft: `calc(env(safe-area-inset-left) + ${railInset() + 16}px)`,
          paddingRight: "calc(env(safe-area-inset-right) + 16px)",
        } as const)
      : ({
          paddingLeft: "calc(env(safe-area-inset-left) + 16px)",
          paddingRight: "calc(env(safe-area-inset-right) + 16px)",
        } as const);
