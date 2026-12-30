import { View, type JSX } from "nsh";
import { TitleBar } from "nsh/base";
import { isAvailable as isDesktopAvailable } from "nsh/desktop";
import { IconButton, MiuixText, Tooltip } from "nsh-miuix";
import { colors } from "../app/theme";
import { railInset } from "./Page";

/**
 * A page's own 52pt borderless Miuix title bar on the desktops and web (`Screen` puts it in `NavPage`'s `header`):
 * back, title, trailing actions, on Miuix's `surface` ground. On desktops it is `nsh/base`'s `TitleBar`, offset past
 * any expanded floating navigation rail so macOS traffic lights are cleared only when the bar spans the leading edge.
 */
export function AppBar(props: {
  title: string;
  onBack?: () => void;
  backLabel?: string;
  trailing?: JSX.Element;
}) {
  const backLabel = () => props.backLabel ?? "Back";
  const content = (
    <>
      <If when={props.onBack}>
        <Tooltip
          trigger={
            <IconButton
              icon="Back"
              size="sm"
              accessibilityLabel={backLabel()}
              onPress={props.onBack}
              testID="back"
            />
          }
        >
          {backLabel()}
        </Tooltip>
      </If>
      <View class="min-w-0 flex-1 px-1">
        <MiuixText role="header" textType="title4" weight="semibold" class="truncate">
          {props.title}
        </MiuixText>
      </View>
      <If when={props.trailing}>{(tr) => tr()}</If>
    </>
  );
  if (isDesktopAvailable)
    return (
      <View class="shrink-0" style={{ backgroundColor: colors.background }}>
        <TitleBar
          class="shrink-0 flex-row items-center"
          style={{
            minHeight: 52,
            backgroundColor: "transparent",
            marginLeft: railInset(),
          }}
        >
          <View
            class="min-w-0 flex-1 flex-row items-center gap-1"
            style={{
              paddingLeft: props.onBack ? 8 : 16,
              paddingRight: 12,
            }}
          >
            {content}
          </View>
        </TitleBar>
      </View>
    );
  return (
    <View class="shrink-0 pt-[env(safe-area-inset-top)]" style={{ backgroundColor: colors.background }}>
      <View
        class="flex-row items-center gap-1"
        style={{
          height: 52,
          paddingLeft: `calc(env(safe-area-inset-left) + ${railInset() + (props.onBack ? 8 : 16)}px)`,
          paddingRight: "calc(env(safe-area-inset-right) + 12px)",
        }}
      >
        {content}
      </View>
    </View>
  );
}
