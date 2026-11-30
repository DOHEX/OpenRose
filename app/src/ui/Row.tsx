import { Text, View, type JSX, type StyleProp, type ViewStyle } from "nsh";
import { Button as BaseButton } from "nsh/base";
import { Icon } from "./Icon";
import type { IconName } from "./icons";
import { wash } from "./motion";

export interface RowProps {
  /** The leading icon, in a fixed lane so labels stay on one spine whether or not a row has one. */
  icon?: IconName;
  title: string;
  /** A badge beside the title (a state of the thing the row controls). */
  badge?: JSX.Element;
  /** Secondary text under the title. */
  description?: string;
  /** Dims the row and its text; a disabled row shows no hover or press. */
  disabled?: boolean;
  /** Makes the whole row a button (navigation, a command). */
  onPress?: () => void;
  /** Persistent selection, shown through the row's own surface. */
  selected?: boolean;
  /** For a row that discloses more rows below it: it reads as selected while they are shown. */
  expanded?: boolean;
  /** The end lane: a value, a badge, a control, a chevron. */
  trailing?: JSX.Element;
  /** Full-width content under the text: a segmented control, a slider. */
  children?: JSX.Element;
  testID?: string;
  accessibilityLabel?: string;
  /** Inline style for motion (an entrance); looks come from variants. */
  style?: StyleProp<ViewStyle>;
}

// Hairline owned by the lower row; the first row of a group has none.
const box = "border-t border-border first:border-t-0";

function Body(props: RowProps) {
  return (
    <View class="min-h-12 gap-2 px-4 py-3">
      <View class="flex-row items-center gap-3">
        <View class="size-6 items-center justify-center">
          <If when={props.icon}>{(name) => <Icon name={name()} size="md" tone="muted" />}</If>
        </View>
        <View class="min-w-0 flex-1 gap-0.5">
          <View class="flex-row flex-wrap items-center gap-2">
            <Text class="text-sm text-foreground">{props.title}</Text>
            {props.badge}
          </View>
          <If when={props.description}>{(d) => <Text class="text-xs text-muted-foreground">{d()}</Text>}</If>
        </View>
        {props.trailing}
      </View>
      <If when={props.children}>
        <View class="pl-9">{props.children}</View>
      </If>
    </View>
  );
}

/** A list row: icon lane, title and description, end lane. A row with `onPress` is a button; otherwise it hosts controls. */
export function Row(props: RowProps) {
  return (
    <If
      when={props.onPress}
      else={
        <View testID={props.testID} style={props.style} disabled={props.disabled} class={`${box} disabled:opacity-50`}>
          <Body {...props} />
        </View>
      }
    >
      <BaseButton
        onPress={props.onPress}
        disabled={props.disabled}
        selected={props.selected ?? props.expanded}
        testID={props.testID}
        style={props.style}
        accessibilityLabel={props.accessibilityLabel}
        class={`${box} ${wash} hover:bg-muted active:bg-accent selected:bg-accent focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring disabled:opacity-50`}
      >
        <Body {...props} />
      </BaseButton>
    </If>
  );
}

/** A titled group of rows on one card surface. */
export function Section(props: { title?: string; footer?: string; testID?: string; children?: JSX.Element }) {
  return (
    <View class="gap-2" testID={props.testID}>
      <If when={props.title}>
        {(title) => (
          <Text role="header" class="px-1 text-sm font-medium text-muted-foreground">
            {title()}
          </Text>
        )}
      </If>
      <View class="overflow-hidden rounded-xl border border-border bg-card">{props.children}</View>
      <If when={props.footer}>{(f) => <Text class="px-1 text-xs text-muted-foreground">{f()}</Text>}</If>
    </View>
  );
}
