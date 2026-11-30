import { Text, View, type JSX } from "nsh";
import { Menu as BaseMenu, MenuItem as BaseMenuItem, MenuSeparator as BaseMenuSeparator } from "nsh/base";
import { Icon } from "./Icon";
import type { IconName } from "./icons";
import { popupMotion } from "./popup";

/** A drop-down of commands attached to its trigger, one popup surface. */
export function Menu(props: { trigger: JSX.Element; testID?: string; children?: JSX.Element }) {
  return (
    <BaseMenu
      offset={4}
      align="end"
      testID={props.testID}
      trigger={props.trigger}
      popupClass={popupMotion.popupClass}
      popupStartingClass={popupMotion.popupStartingClass}
      popupEndingClass={popupMotion.popupEndingClass}
    >
      {props.children}
    </BaseMenu>
  );
}

/** One command, or with `checked` one choice of a short flat list. */
export function MenuItem(props: {
  label: string;
  icon?: IconName;
  checked?: boolean;
  testID?: string;
  onSelect?: () => void;
}) {
  return (
    <BaseMenuItem
      onSelect={props.onSelect}
      checked={props.checked}
      testID={props.testID}
      accessibilityLabel={props.label}
      class="min-h-8 flex-row items-center gap-2 rounded-(--radius-inset) px-2 hover:bg-accent focus:bg-accent pointer-coarse:min-h-11"
    >
      <View class="size-4 items-center justify-center">
        <If when={props.checked} else={props.icon ? <Icon name={props.icon} size="sm" tone="muted" /> : undefined}>
          <Icon name="check" size="sm" tone="foreground" />
        </If>
      </View>
      <Text class="text-sm text-popover-foreground">{props.label}</Text>
    </BaseMenuItem>
  );
}

/** A title that is not an item, above a flat group of choices. */
export function MenuLabel(props: { children?: JSX.Element }) {
  return <Text class="px-2 pb-1 pt-1.5 text-xs text-muted-foreground">{props.children}</Text>;
}

/** A hairline between menu groups. */
export function MenuSeparator() {
  return <BaseMenuSeparator class="my-1 h-px bg-border" />;
}
