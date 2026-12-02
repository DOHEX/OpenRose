import { horizontalSizeClass, platform, type JSX } from "nsh";
import { t } from "nsh/i18n";
import { NavPage } from "shadcn-nsh";
import { header } from "shadcn-nsh/theme";
import { AppBar } from "./AppBar";

const systemHeader = platform.os === "ios" || platform.os === "android";

export interface ScreenProps {
  title: string;
  trailing?: JSX.Element;
  testID?: string;
  popOnBack?: boolean;
  onBackPress?: () => void;
  /** Whether the owning tab is active (default true); hides inactive desktop headers from the header host. */
  active?: boolean;
  /** A pushed page: the system tab bar leaves with the push and returns with the pop (iOS and Android). */
  hidesBottomBarWhenPushed?: boolean;
  children?: JSX.Element;
}

/**
 * One page inside a `NavStack`: renders `NavPage` directly so NSH recognizes it as a stack screen.
 * Desktop draws `AppBar` (with `windowDrag` and `titleBar()` window-control clearance);
 * iOS and Android use the system navigation bar (`headerRight` and `headerStyle`) without `AppBar`.
 */
export function Screen(props: ScreenProps) {
  return (
    <NavPage
      title={props.title}
      headerRight={systemHeader ? props.trailing : undefined}
      headerStyle={header.headerStyle}
      testID={props.testID}
      hidesBottomBarWhenPushed={props.hidesBottomBarWhenPushed}
      popOnBack={props.popOnBack}
      onBackPress={props.onBackPress}
      header={
        systemHeader
          ? undefined
          : (page) => (
              <If when={props.active !== false}>
                <AppBar
                  title={props.title}
                  onBack={page.pages() > 1 ? () => page.back() : undefined}
                  backLabel={t("back")}
                  trailing={props.trailing}
                  clearLeft={horizontalSizeClass() !== "regular"}
                />
              </If>
            )
      }
    >
      {props.children}
    </NavPage>
  );
}
