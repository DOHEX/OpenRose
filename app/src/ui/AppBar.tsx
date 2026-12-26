import { Text, View, type JSX } from "nsh";
import { isAvailable as isDesktopAvailable } from "nsh/desktop";
import { Icon } from "nsh-icon";
import { ArrowLeft } from "nsh-icon-lucide";
import { IconButton, TitleBar } from "shadcn-nsh";
import { colors, stroke } from "shadcn-nsh/theme";

/**
 * A page's own title bar on the desktops and the web (`Screen` puts it in `NavPage`'s `header`): back, title, trailing
 * actions, on the app's surface. On desktops it is `shadcn-nsh`'s `TitleBar`, which drags and zooms the window and
 * clears the system's window controls where it overlaps them; elsewhere a plain row clear of the safe-area insets.
 */
export function AppBar(props: {
  title: string;
  /** Shows a back button that calls this. */
  onBack?: () => void;
  backLabel?: string;
  trailing?: JSX.Element;
}) {
  const content = (
    <>
      <If when={props.onBack}>
        <IconButton
          variant="ghost"
          accessibilityLabel={props.backLabel ?? "Back"}
          onPress={props.onBack}
          testID="back"
        >
          <Icon icon={ArrowLeft} size={20} class="text-foreground" />
        </IconButton>
      </If>
      <Text role="header" class="min-w-0 flex-1 truncate px-1 text-base font-semibold text-foreground">
        {props.title}
      </Text>
      <If when={props.trailing}>{(tr) => tr()}</If>
    </>
  );
  if (isDesktopAvailable)
    return (
      <TitleBar
        style={barStyle()}
        contentStyle={{ gap: 4, paddingLeft: props.onBack ? 8 : 12, paddingRight: 8 }}
      >
        {content}
      </TitleBar>
    );
  return (
    <View class="pt-[env(safe-area-inset-top)]" style={barStyle()}>
      <View class="flex-row items-center gap-1" style={{ height: 44, ...rowInsets }}>
        {content}
      </View>
    </View>
  );
}

/** The app's surface under a hairline, at least 44 tall. */
function barStyle() {
  return {
    minHeight: 44,
    flexShrink: 0,
    backgroundColor: colors.background,
    borderBottomWidth: stroke.hairline,
    borderBottomColor: colors.line,
  };
}

/** `px-2`, plus the side insets. */
const rowInsets = {
  paddingLeft: "calc(env(safe-area-inset-left) + 8px)",
  paddingRight: "calc(env(safe-area-inset-right) + 8px)",
} as const;
