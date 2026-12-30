import { computed, context, signal, View, windowSize, type JSX } from "nsh";
import { ScrollArea } from "nsh-miuix";

const bottomBarSource = signal<{ read: () => number }>({ read: () => 0 });
const railSource = signal<{ read: () => number }>({ read: () => 0 });
const railOccupiedSource = signal<{ read: () => number }>({ read: () => 0 });
const topCapsuleSource = signal<{ read: () => boolean }>({ read: () => false });

/** Screen-level overlaid header inset provided by `Screen` for descendant `Page` scroll areas. */
export const PageTopInsetContext = context(0);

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

/** Effective horizontal width available to the active content pane after subtracting any expanded navigation rail. */
export const paneWidth = computed(() => Math.max(0, windowSize().width - railOccupiedSource().read()));

/** Registers the horizontal width occupied by the expanded navigation rail (floating or docked). */
export function setRailOccupied(read: () => number) {
  railOccupiedSource.set({ read });
}

/** Whether the centered desktop/tablet `TopNavigationCapsule` is currently shown. */
export const topCapsuleShown = computed(() => topCapsuleSource().read());

/** Registers whether `TopNavigationCapsule` currently occupies top center. */
export function setTopCapsuleShown(read: () => boolean) {
  topCapsuleSource.set({ read });
}

/**
 * The scrolling body of a screen backed by Miuix `ScrollArea` inside `Screen`'s `ScrollSync`, so `ScrollArea` handles
 * floating-rail clearance, safe areas, smooth wheel gliding, elastic overscroll, boundary haptics, and pull-to-refresh.
 */
export function Page(props: {
  testID?: string;
  refreshing?: boolean;
  onRefresh?: () => void;
  children?: JSX.Element;
}) {
  const topInset = PageTopInsetContext();
  return (
    <ScrollArea
      emitScroll={false}
      topInset={topInset}
      bottomInset={bottomBarInset()}
      pullToRefresh={props.onRefresh != null}
      refreshing={props.refreshing}
      onRefresh={props.onRefresh}
    >
      <View testID={props.testID} class="items-center px-3 pb-6">
        <View class="w-full max-w-xl gap-3">{props.children}</View>
      </View>
    </ScrollArea>
  );
}
