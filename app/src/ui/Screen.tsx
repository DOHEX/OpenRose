import { horizontalSizeClass, platform, View, type JSX } from "nsh";
import { NavPage as BaseNavPage } from "nsh/base";
import { t } from "nsh/i18n";
import { colors, header } from "shadcn-nsh/theme";
import { AppBar } from "./AppBar";

const systemHeader = platform.os === "ios" || platform.os === "android";

export interface ScreenProps {
  title: string;
  trailing?: JSX.Element;
  testID?: string;
  /** Shows a back button in the desktop `AppBar` and invokes it on press (mobile uses the system back button). */
  onBack?: () => void;
  popOnBack?: boolean;
  onBackPress?: () => void;
  /** A pushed page: the system tab bar leaves with the push and returns with the pop (iOS and Android). */
  hidesBottomBarWhenPushed?: boolean;
  children?: JSX.Element;
}

/**
 * One page inside a `NavStack`: renders `nsh/base`'s `NavPage` directly so NSH recognizes it as a stack screen.
 * On iOS and Android, uses the system navigation bar (`headerRight` and `headerStyle`).
 * On desktop and web, draws `AppBar` at the top of the page container rather than in `NavPage`'s `header` slot: in
 * NSH 0.8.1 the headers of pages in a stack hidden with `display: none` (the inactive tabs') still show, over the
 * active page's header (longbridge/nsh#4348). Back to the `header` slot once that is fixed.
 * On Android the content sits in a view of its own painting the page's background: in NSH 0.8.1 a page's own
 * `backgroundColor` is drawn once, and a later change (the app's color mode, `setColorScheme`) is applied but not
 * redrawn until the page is laid out at a new size (longbridge/nsh#4381). Back to the page's own background once that
 * is released. iOS keeps the content directly in the page, where UIKit finds its scroll view for the large title.
 */
export function Screen(props: ScreenProps) {
  const handleBack = () => {
    props.onBackPress?.();
    if (props.popOnBack !== false) props.onBack?.();
  };
  return (
    <BaseNavPage
      title={props.title}
      headerRight={systemHeader ? props.trailing : undefined}
      headerStyle={header.headerStyle}
      testID={props.testID}
      hidesBottomBarWhenPushed={props.hidesBottomBarWhenPushed}
      popOnBack={props.popOnBack}
      onBackPress={props.onBackPress}
      style={{ flex: 1, backgroundColor: colors.background }}
    >
      {platform.os === "ios" ? (
        props.children
      ) : platform.os === "android" ? (
        <View style={{ flex: 1, minHeight: 0, backgroundColor: colors.background }}>{props.children}</View>
      ) : (
        <View style={{ flex: 1, minHeight: 0, backgroundColor: colors.background }}>
          <AppBar
            title={props.title}
            onBack={props.onBack ? handleBack : undefined}
            backLabel={t("back")}
            trailing={props.trailing}
            clearLeft={horizontalSizeClass() !== "regular"}
          />
          {props.children}
        </View>
      )}
    </BaseNavPage>
  );
}
