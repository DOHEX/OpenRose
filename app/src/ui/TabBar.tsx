import { createAnimatedValue, effect, linkedSignal, Text, untracked, View } from "nsh";
import { Tab, Tabs } from "nsh/base";
import { Haptics, isAvailable as isMobileAvailable } from "nsh/mobile";
import { Icon } from "nsh-icon";
import { alpha, animate, colors, feedback, follow, motion, rounded, stroke, surface } from "shadcn-nsh/theme";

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
  /**
   * `docked`: a full-width strip on the chrome surface, a hairline above it, reaching into the bottom safe area; on
   * touch screens its tabs are as tall as the capsule. `floating`: a capsule held off the window's edges, lifted by the
   * overlay surface's shadow and edge, a pill gliding to the selected tab; place it over the pages (`absolute`), which
   * pad their end by its height.
   */
  variant?: "docked" | "floating";
  /**
   * The overlay surface's blur of the content behind (`backdropFilter`) under a thinner fill of its color
   * (`BLURRED_FILL`), in either look; else an opaque fill. Only where the platform draws the blur: without it, the
   * content's edges would show through.
   */
  blur?: boolean;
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
 * How opaque the blurred bar's fill is. The overlay surface's own 0.88 let the blur barely show under a bar; 0.72 is the
 * floor the theme's glass recipe keeps for a fill over a blur, so labels stay legible over any content.
 */
const BLURRED_FILL = 0.72;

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
          blur={props.blur}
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
        blur={props.blur}
        accessibilityLabel={props.accessibilityLabel}
        testID={props.testID}
      />
    </If>
  );
}

/** One look of the bar, fixed for its life (`floating` is read once). */
function TabBarFrame<Id extends string>(props: Omit<TabBarProps<Id>, "variant"> & { floating: boolean }) {
  const floating = props.floating;
  const away = createAnimatedValue(props.hidden ? 1 : 0);
  let wasHidden = untracked(() => !!props.hidden);
  const present = linkedSignal(() => {
    const hide = !!props.hidden;
    if (!floating) return !hide;
    return !hide || !wasHidden;
  });
  effect(() => {
    const hide = !!props.hidden;
    if (hide === wasHidden) return;
    wasHidden = hide;
    if (!floating) return;
    void animate(away, hide ? 1 : 0, { ...motion.base, spring: motion.springOf("smooth") }).then(({ finished }) => {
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
          ...(props.blur
            ? {
                backgroundColor: alpha(colors.popover, BLURRED_FILL),
                backdropFilter: surface("overlay").style.backdropFilter,
              }
            : { backgroundColor: surface("chrome").style.backgroundColor ?? colors.background }),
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
          props.blur
            ? { backgroundColor: alpha(colors.popover, BLURRED_FILL) }
            : { backgroundColor: colors.card, backdropFilter: "none" },
          {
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

/**
 * The docked tab's press and hover wash, as `group-` classes on the pill behind its icon (Material's navigation bar
 * shape) rather than across the whole cell: the theme's ghost press tint, and its hover fill on an unselected tab.
 */
function pillWash(selected: boolean): string {
  const pressed = String(feedback.press("ghost").activeStyle.backgroundColor ?? "").replace(/\s+/g, "_");
  const hovered = selected ? "" : String(feedback.hoverStyle().backgroundColor ?? "").replace(/\s+/g, "_");
  return [hovered && `group-hover:bg-[color:${hovered}]`, pressed && `group-active:bg-[color:${pressed}]`]
    .filter(Boolean)
    .join(" ");
}

function TabBarTab(props: { item: TabBarItem; floating: boolean; selected: boolean; onPress: () => void }) {
  const on = follow(() => (props.selected ? 1 : 0), motion.base);
  const off = on.interpolate({ inputRange: [0, 1], outputRange: [1, 0] });
  const press = feedback.press("ghost", { compact: true });
  const docked = !props.floating;
  const tall = docked && isMobileAvailable;
  const iconSize = props.floating || tall ? 24 : 16;
  const icon = (
    <View class={iconSize === 24 ? "size-6" : "size-4"}>
      <View class="absolute" style={{ opacity: off }}>
        <Icon icon={props.item.icon} size={iconSize} class="text-muted-foreground" />
      </View>
      <View class="absolute" style={{ opacity: on }}>
        <Icon icon={props.item.icon} size={iconSize} class="text-primary" />
      </View>
    </View>
  );
  return (
    <Tab
      testID={`tab-${props.item.id}`}
      class={docked ? "group" : undefined}
      selected={props.selected}
      onPress={props.onPress}
      style={[
        {
          flex: 1,
          alignItems: "center",
          justifyContent: "center",
          gap: 2,
          minHeight: tall ? CAPSULE : 48,
          ...(props.floating ? rounded(CAPSULE / 2, CAPSULE_PAD) : { paddingVertical: 6 }),
        },
        press.transition,
      ]}
      hoverStyle={docked || props.selected ? undefined : feedback.hoverStyle()}
      activeStyle={docked ? undefined : press.activeStyle}
      focusVisibleStyle={feedback.focusRing({ inset: true })}
    >
      {docked ? (
        <View
          class={`${tall ? "h-8 w-16" : "h-6 w-12"} items-center justify-center rounded-full ${pillWash(props.selected)}`}
          style={motion.transition("background-color", "instant")}
        >
          {icon}
        </View>
      ) : (
        icon
      )}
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
