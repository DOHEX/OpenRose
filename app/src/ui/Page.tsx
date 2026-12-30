import { context, View, windowSize, type JSX } from "nsh";
import { ScrollArea } from "nsh-miuix";

export const TITLE_BAR_HEIGHT = 52;
export const RAIL_WIDTH = 250;
export const RAIL_OUTER_MARGIN = 12;
export const RAIL_CLEARANCE = RAIL_WIDTH + RAIL_OUTER_MARGIN;
export const FLOATING_BAR_INSET = 78;

/** Reactive layout accessors provided by `AppShell` to descendants inside the main `Scaffold`. */
export interface ShellLayout {
  /** Leading width overlapped by an expanded floating navigation rail; 0 when docked, collapsed, or compact. */
  railInset: () => number;
  /** Effective horizontal width available to the active content pane. */
  paneWidth: () => number;
  /** Height reserved by a floating bottom bar on root pages; 0 when docked or on regular widths. */
  floatingBarInset: () => number;
  /** Height reserved by a floating bottom bar over the active route (for shell-level overlays). */
  activeBottomBarInset: () => number;
  /** Whether a docked bottom bar currently occupies the bottom of `Scaffold` outside `props.children`. */
  dockedBottomBarShown: () => boolean;
  /** Whether `TopNavigationCapsule` currently occupies top center. */
  topCapsuleShown: () => boolean;
}

const defaultShellLayout: ShellLayout = {
  railInset: () => 0,
  paneWidth: () => windowSize().width,
  floatingBarInset: () => 0,
  activeBottomBarInset: () => 0,
  dockedBottomBarShown: () => false,
  topCapsuleShown: () => false,
};

/** Tree-scoped shell geometry context; non-shell windows (`QuickPanel`, `TrayPanel`) read zero defaults. */
export const ShellLayoutContext = context<ShellLayout>(defaultShellLayout);

/** Screen-level inset metadata provided by `Screen` for descendant `Page` scroll areas. */
export interface PageInsets {
  top: number;
  isRoot: boolean;
}

export const PageInsetsContext = context<PageInsets>({ top: 0, isRoot: false });

/** Formats a CSS leading padding value combining `safe-area-inset-left`, floating rail clearance, and extra spacing. */
export function safeLeadingInset(rail: number, extra = 0) {
  const total = rail + extra;
  return total > 0
    ? (`calc(env(safe-area-inset-left) + ${total}px)` as const)
    : ("env(safe-area-inset-left)" as const);
}

/** Formats a CSS trailing padding value combining `safe-area-inset-right` and optional extra spacing. */
export function safeTrailingInset(extra = 0) {
  return extra > 0
    ? (`calc(env(safe-area-inset-right) + ${extra}px)` as const)
    : ("env(safe-area-inset-right)" as const);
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
  const shell = ShellLayoutContext();
  const insets = PageInsetsContext();
  return (
    <ScrollArea
      emitScroll={false}
      topInset={insets.top}
      bottomInset={insets.isRoot ? shell.floatingBarInset() : 0}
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
