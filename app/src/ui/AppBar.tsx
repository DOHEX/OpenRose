import { Text, View, type JSX } from "nsh";
import { TitleBar } from "nsh/base";
import { IconButton } from "shadcn-nsh";
import { colors } from "shadcn-nsh/theme";
import { AppIcon } from "./AppIcon";

/**
 * The window's own title bar: back, title, trailing actions, on the app's surface. On phones it sits below the status
 * bar and keeps its row clear of a cutout at the side (the safe area; zero on desktops).
 */
export function AppBar(props: {
  title: string;
  /** Shows a back button that calls this. */
  onBack?: () => void;
  backLabel?: string;
  trailing?: JSX.Element;
}) {
  return (
    <TitleBar
      class="pt-[env(safe-area-inset-top)]"
      style={{
        backgroundColor: colors.background,
        borderBottomWidth: 0.5,
        borderBottomColor: colors.line,
      }}
    >
      <View class="h-11 flex-1 flex-row items-center gap-1" style={rowInsets}>
        <If when={props.onBack}>
          <IconButton
            variant="ghost"
            accessibilityLabel={props.backLabel ?? "Back"}
            onPress={props.onBack}
            testID="back"
          >
            <AppIcon name="arrow-left" size="md" />
          </IconButton>
        </If>
        <Text role="header" class="flex-1 px-1 text-base font-semibold text-foreground">
          {props.title}
        </Text>
        {props.trailing}
      </View>
    </TitleBar>
  );
}

/** `px-2`, plus the side insets. */
const rowInsets = {
  paddingLeft: "calc(env(safe-area-inset-left) + 8px)",
  paddingRight: "calc(env(safe-area-inset-right) + 8px)",
} as const;
