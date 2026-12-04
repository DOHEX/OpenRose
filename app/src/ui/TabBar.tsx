import { createAnimatedValue, effect, signal, Text, View } from "nsh";
import { Tab, Tabs } from "nsh/base";
import { Haptics, isAvailable as isMobileAvailable } from "nsh/mobile";
import { animate, colors, feedback, follow, motion, rounded, stroke, surface } from "shadcn-nsh/theme";
import { AppIcon } from "./AppIcon";
import type { IconName } from "./icons";

/** One top-level section of the bar. */
export interface TabBarItem<Id extends string = string> {
  id: Id;
  label: string;
  icon: IconName;
}

export interface TabBarProps<Id extends string> {
  items: TabBarItem<Id>[];
  /** The selected item's `id`. The app owns it: a press reports `onSelect`. */
  selected: Id;
  onSelect: (id: Id) => void;
  /**
   * `docked`: a full-width strip on the chrome surface under the pages, a hairline above it, reaching into the bottom
   * safe area. `floating`: a capsule held off the window's edges, lifted by the overlay surface's shadow and edge, a pill
   * gliding to the selected tab; place it over the pages (`absolute`), which pad their end by its height. Its fill is
   * the opaque card color: Android draws no backdrop blur, and a translucent fill showed the content's edges through it.
   */
  variant?: "docked" | "floating";
  /** Out of sight (a pushed page): `docked` leaves at once, `floating` slides down and fades. */
  hidden?: boolean;
  /** What screen readers call the list. */
  accessibilityLabel: string;
  testID?: string;
}

/** The floating capsule's height, and the padding between it and its tabs (and the selection pill). */
const CAPSULE = 64;
const CAPSULE_PAD = 4;

/** How far the floating bar travels as it leaves: its height and the gap under it, clear of the gesture bar. */
const FLOAT_TRAVEL = CAPSULE + 48;

/**
 * The app's bottom tab bar, drawn from the theme so it matches the pages on every platform it is used on. A change of
 * `variant` builds the bar again in the other look.
 */
export function TabBar<Id extends string>(props: TabBarProps<Id>) {
  return (
    <If
      when={props.variant === "floating"}
      else={
        <TabBarFrame
          floating={false}
          items={props.items}
          selected={props.selected}
          onSelect={props.onSelect}
          hidden={props.hidden}
          accessibilityLabel={props.accessibilityLabel}
          testID={props.testID}
        />
      }
    >
      <TabBarFrame
        floating
        items={props.items}
        selected={props.selected}
        onSelect={props.onSelect}
        hidden={props.hidden}
        accessibilityLabel={props.accessibilityLabel}
        testID={props.testID}
      />
    </If>
  );
}

/** One look of the bar, fixed for its life (`floating` is read once). */
function TabBarFrame<Id extends string>(props: Omit<TabBarProps<Id>, "variant"> & { floating: boolean }) {
  const floating = props.floating;
  // 0 shown, 1 away. The bar stays laid out while it slides, and leaves the tree's layout once it is out of sight.
  const away = createAnimatedValue(props.hidden ? 1 : 0);
  const present = signal(!props.hidden);
  effect(() => {
    const hide = !!props.hidden;
    if (!floating) {
      present.set(!hide);
      return;
    }
    if (!hide) present.set(true);
    void animate(away, hide ? 1 : 0, { ...motion.default, spring: motion.springOf("smooth") }).then(({ finished }) => {
      if (finished && hide && props.hidden) present.set(false);
    });
  });

  const select = (id: Id) => {
    if (id !== props.selected && isMobileAvailable) Haptics.selection();
    props.onSelect(id);
  };

  const list = (
    <Tabs
      orientation="horizontal"
      accessibilityLabel={props.accessibilityLabel}
      // A tab list is as wide as its tabs unless told otherwise: `w-full` lets each `flex: 1` tab take its share.
      class={floating ? "w-full flex-1 flex-row items-stretch" : "w-full flex-row items-stretch"}
      indicatorStyle={
        floating
          ? { top: 0, bottom: 0, ...rounded(CAPSULE / 2, CAPSULE_PAD), backgroundColor: colors.accent }
          : undefined
      }
    >
      <Each of={props.items} key={(item) => item.id}>
        {(item) => (
          <TabBarTab
            item={item()}
            floating={floating}
            selected={props.selected === item().id}
            onPress={() => select(item().id)}
          />
        )}
      </Each>
    </Tabs>
  );

  if (!floating) {
    return (
      <View
        testID={props.testID}
        style={{
          display: present() ? "flex" : "none",
          backgroundColor: surface("chrome").style.backgroundColor ?? colors.background,
          borderTopWidth: stroke.hairline,
          borderTopColor: colors.line,
          paddingBottom: "env(safe-area-inset-bottom)",
        }}
      >
        {list}
      </View>
    );
  }

  return (
    <View
      testID={props.testID}
      style={{
        display: present() ? "flex" : "none",
        pointerEvents: "box-none",
        alignItems: "center",
        paddingLeft: "calc(env(safe-area-inset-left) + 16px)",
        paddingRight: "calc(env(safe-area-inset-right) + 16px)",
        paddingBottom: "calc(env(safe-area-inset-bottom) + 12px)",
        opacity: away.interpolate({ inputRange: [0, 1], outputRange: [1, 0] }),
        transform: [{ translateY: away.interpolate({ inputRange: [0, 1], outputRange: [0, FLOAT_TRAVEL] }) }],
      }}
    >
      <View
        testID={props.testID && `${props.testID}-capsule`}
        {...surface("overlay").platformProps}
        style={[
          surface("overlay").style,
          {
            // Over `surface("overlay").style`'s translucent fill.
            backgroundColor: colors.card,
            width: "100%",
            maxWidth: 420,
            height: CAPSULE,
            padding: CAPSULE_PAD,
            ...rounded(CAPSULE / 2),
          },
        ]}
      >
        {list}
      </View>
    </View>
  );
}

function TabBarTab(props: { item: TabBarItem; floating: boolean; selected: boolean; onPress: () => void }) {
  // The ink crosses from muted to primary as the selection arrives.
  const on = follow(() => (props.selected ? 1 : 0), motion.default);
  const off = on.interpolate({ inputRange: [0, 1], outputRange: [1, 0] });
  const press = feedback.press("ghost", { compact: true });
  const iconSize = props.floating ? "lg" : "sm";
  return (
    <Tab
      testID={`tab-${props.item.id}`}
      selected={props.selected}
      onPress={props.onPress}
      style={[
        {
          flex: 1,
          alignItems: "center",
          justifyContent: "center",
          gap: 2,
          minHeight: 48,
          ...(props.floating ? rounded(CAPSULE / 2, CAPSULE_PAD) : { paddingVertical: 6 }),
        },
        press.transition,
      ]}
      hoverStyle={props.selected ? undefined : feedback.hoverStyle()}
      activeStyle={press.activeStyle}
      focusVisibleStyle={feedback.focusRing({ inset: true })}
    >
      <View class={iconSize === "lg" ? "size-6" : "size-4"}>
        <View class="absolute" style={{ opacity: off }}>
          <AppIcon name={props.item.icon} size={iconSize} tone="muted" />
        </View>
        <View class="absolute" style={{ opacity: on }}>
          <AppIcon name={props.item.icon} size={iconSize} tone="primary" />
        </View>
      </View>
      <Text
        maxFontSizeMultiplier={1.2}
        style={{
          numberOfLines: 1,
          fontSize: props.floating ? 11 : 12,
          fontWeight: props.selected ? "600" : "500",
          color: on.interpolate({ inputRange: [0, 1], outputRange: [colors.mutedForeground, colors.primary] }),
        }}
      >
        {props.item.label}
      </Text>
    </Tab>
  );
}
