import { Text, View, type JSX } from "nsh";
import { TitleBar } from "nsh/base";
import { IconButton } from "./IconButton";

/** The window's own title bar: back, title, trailing actions, on the app's surface. */
export function AppBar(props: {
  title: string;
  /** Shows a back button that calls this. */
  onBack?: () => void;
  backLabel?: string;
  trailing?: JSX.Element;
}) {
  return (
    <TitleBar class="h-11 border-b border-border bg-background">
      <View class="flex-1 flex-row items-center gap-1 px-2">
        <If when={props.onBack}>
          <IconButton
            icon="arrow-left"
            accessibilityLabel={props.backLabel ?? "Back"}
            onPress={props.onBack}
            testID="back"
          />
        </If>
        <Text role="header" class="flex-1 px-1 text-base font-semibold text-foreground">
          {props.title}
        </Text>
        {props.trailing}
      </View>
    </TitleBar>
  );
}
