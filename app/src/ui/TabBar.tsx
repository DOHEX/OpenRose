import { Haptics, isAvailable as isMobileAvailable } from "nsh/mobile";
import { NavigationBar, NavigationBarItem } from "nsh-miuix";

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
  /** What screen readers call the list. */
  accessibilityLabel: string;
  testID?: string;
}

/**
 * The app's compact bottom tab bar across all platforms, backed by `nsh-miuix` `NavigationBar` / `NavigationBarItem`
 * (`role="tablist"`) inside `Scaffold`'s `bottomBar` slot. Floating mode keeps the OS4 `glass` layout with icon + text
 * labels and liquid drag-scrub, following the root `ThemeScope`'s `themeStyle` (`os4` frosted glass vs `os3` opaque).
 */
export function TabBar<Id extends string>(props: TabBarProps<Id>) {
  const select = (id: Id) => {
    if (id !== props.selected && isMobileAvailable) Haptics.selection();
    props.onSelect(id);
  };
  const isFloating = () => props.variant === "floating";

  return (
    <NavigationBar
      testID={props.testID}
      role="tablist"
      floating={isFloating()}
      glass={isFloating()}
      maxWidth={isFloating() ? 420 : undefined}
      accessibilityLabel={props.accessibilityLabel}
    >
      <Each of={props.items} key={(item) => item.id}>
        {(item) => (
          <NavigationBarItem
            testID={`tab-${item().id}`}
            label={item().label}
            icon={item().icon}
            selected={props.selected === item().id}
            onPress={() => select(item().id)}
          />
        )}
      </Each>
    </NavigationBar>
  );
}
