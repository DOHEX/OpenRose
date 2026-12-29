import { Haptics, isAvailable as isMobileAvailable } from "nsh/mobile";
import { NavigationBar, NavigationBarItem, ThemeScope } from "nsh-miuix";
import { colors } from "../theme";

/** One top-level section of the bar. */
export interface TabBarItem<Id extends string = string> {
  id: Id;
  label: string;
  icon: string;
}

export interface TabBarProps<Id extends string> {
  items: TabBarItem<Id>[];
  /** The selected item's `id`. The app owns it: a press reports `onSelect`. */
  selected: Id;
  onSelect: (id: Id) => void;
  /** `docked`: full-width Miuix bottom bar. `floating`: OS4 floating capsule above the bottom safe area. */
  variant?: "docked" | "floating";
  /** Enables OS4 frosted glass material in floating mode; falls back to opaque card fill when off. */
  blur?: boolean;
  /** Hides the bar when mounted outside `Scaffold`'s own `showBottomBar` presence management. */
  hidden?: boolean;
  /** What screen readers call the list. */
  accessibilityLabel: string;
  testID?: string;
}

function TabBarItems<Id extends string>(props: {
  items: TabBarItem<Id>[];
  selected: Id;
  onSelect: (id: Id) => void;
}) {
  return (
    <Each of={props.items} key={(item) => item.id}>
      {(item) => (
        <NavigationBarItem
          testID={`tab-${item().id}`}
          label={item().label}
          icon={item().icon}
          selected={props.selected === item().id}
          onPress={() => props.onSelect(item().id)}
        />
      )}
    </Each>
  );
}

/**
 * The app's bottom tab bar on Android and compact desktops, backed by `nsh-miuix` `NavigationBar` / `NavigationBarItem`
 * (`role="tablist"`). Floating mode keeps the OS4 `glass` layout with icon + text labels and liquid drag-scrub, using
 * an opaque `card` token override when blur is off or unavailable (Android < 13).
 */
export function TabBar<Id extends string>(props: TabBarProps<Id>) {
  const select = (id: Id) => {
    if (id !== props.selected && isMobileAvailable) Haptics.selection();
    props.onSelect(id);
  };

  return (
    <If when={!props.hidden}>
      <If
        when={props.variant === "floating"}
        else={
          <NavigationBar
            testID={props.testID}
            role="tablist"
            floating={false}
            glass={false}
            showDivider
            displayMode="iconAndText"
            accessibilityLabel={props.accessibilityLabel}
          >
            <TabBarItems items={props.items} selected={props.selected} onSelect={select} />
          </NavigationBar>
        }
      >
        <ThemeScope tokens={props.blur ? undefined : { "glass-nav-bar-background": colors.card }}>
          <NavigationBar
            testID={props.testID}
            role="tablist"
            floating
            glass
            maxWidth={420}
            displayMode="iconAndText"
            accessibilityLabel={props.accessibilityLabel}
          >
            <TabBarItems items={props.items} selected={props.selected} onSelect={select} />
          </NavigationBar>
        </ThemeScope>
      </If>
    </If>
  );
}
