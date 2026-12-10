import { Text, View, type JSX } from "nsh";
import { isAvailable as isDesktopAvailable, titleBar } from "nsh/desktop";
import { Icon } from "nsh-icon";
import { ArrowLeft } from "nsh-icon-lucide";
import { IconButton } from "shadcn-nsh";
import { colors } from "shadcn-nsh/theme";

/**
 * The window's own title bar: back, title, trailing actions, on the app's surface. On desktops it supports window
 * dragging and reserves room for the system's window controls via `titleBar()`. On phones it sits below the status bar
 * and keeps its row clear of side safe-area insets.
 */
export function AppBar(props: {
  title: string;
  /** Shows a back button that calls this. */
  onBack?: () => void;
  backLabel?: string;
  trailing?: JSX.Element;
  /** Whether to pad the leading edge by `titleBar().left` on desktop (default true; false beside a sidebar). */
  clearLeft?: boolean;
  /** Whether to pad the trailing edge by `titleBar().right` on desktop (default true). */
  clearRight?: boolean;
}) {
  const desktopRowStyle = () => {
    const bar = titleBar();
    const leadingInset = props.onBack ? 8 : 12;
    return {
      height: Math.max(44, bar.height),
      paddingLeft: (props.clearLeft !== false ? bar.left : 0) + leadingInset,
      paddingRight: (props.clearRight !== false ? bar.right : 0) + 8,
    };
  };
  return (
    <View
      desktop={{ windowDrag: true }}
      class={isDesktopAvailable ? undefined : "pt-[env(safe-area-inset-top)]"}
      style={{
        flexShrink: 0,
        backgroundColor: colors.background,
        borderBottomWidth: 0.5,
        borderBottomColor: colors.line,
      }}
    >
      <View
        class="flex-row items-center gap-1"
        style={isDesktopAvailable ? desktopRowStyle() : { height: 44, ...rowInsets }}
      >
        <If when={props.onBack}>
          <View desktop={{ windowDrag: false }}>
            <IconButton
              variant="ghost"
              accessibilityLabel={props.backLabel ?? "Back"}
              onPress={props.onBack}
              testID="back"
            >
              <Icon icon={ArrowLeft} size={20} class="text-foreground" />
            </IconButton>
          </View>
        </If>
        <Text role="header" class="min-w-0 flex-1 truncate px-1 text-base font-semibold text-foreground">
          {props.title}
        </Text>
        <If when={props.trailing}>
          {(tr) => <View desktop={{ windowDrag: false }}>{tr()}</View>}
        </If>
      </View>
    </View>
  );
}

/** `px-2`, plus the side insets. */
const rowInsets = {
  paddingLeft: "calc(env(safe-area-inset-left) + 8px)",
  paddingRight: "calc(env(safe-area-inset-right) + 8px)",
} as const;
