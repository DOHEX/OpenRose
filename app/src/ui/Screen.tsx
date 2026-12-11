import { platform, type JSX } from "nsh";
import { t } from "nsh/i18n";
import { NavPage } from "shadcn-nsh";
import { colors, header } from "shadcn-nsh/theme";
import { AppBar } from "./AppBar";

const systemHeader = platform.os === "ios" || platform.os === "android";

export interface ScreenProps {
  title: string;
  trailing?: JSX.Element;
  testID?: string;
  popOnBack?: boolean;
  onBackPress?: () => void;
  /** A pushed page: the system tab bar leaves with the push and returns with the pop (iOS and Android). */
  hidesBottomBarWhenPushed?: boolean;
  children?: JSX.Element;
}

/**
 * One page inside a `shadcn-nsh` `NavStack`. On iOS and Android the system navigation bar shows the title and
 * `trailing` (`headerRight`, `headerStyle`). On the desktops and the web the page's `header` is `AppBar`, whose
 * `TitleBar` drags and zooms the window and clears its controls; its back button shows while a page lies below and
 * leaves through the stack (`onBackPress`, then the pop `popOnBack` allows).
 */
export function Screen(props: ScreenProps) {
  return (
    <NavPage
      title={props.title}
      headerRight={systemHeader ? props.trailing : undefined}
      headerStyle={header.headerStyle}
      header={(page) => (
        <AppBar
          title={props.title}
          onBack={page.pages() > 1 ? page.back : undefined}
          backLabel={t("back")}
          trailing={systemHeader ? undefined : props.trailing}
        />
      )}
      testID={props.testID}
      hidesBottomBarWhenPushed={props.hidesBottomBarWhenPushed}
      popOnBack={props.popOnBack}
      onBackPress={props.onBackPress}
      style={{ backgroundColor: colors.background }}
    >
      {props.children}
    </NavPage>
  );
}
