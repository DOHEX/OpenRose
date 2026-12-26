import { platform, type JSX, type ScreenAnimation } from "nsh";

/** The screen orientations a page allows while it shows, as `supportedOrientations` names them. */
export type Orientation = "portrait" | "portrait-upside-down" | "landscape" | "landscape-left" | "landscape-right";
import { t } from "nsh/i18n";
import { NavPage } from "shadcn-nsh";
import { colors, header } from "shadcn-nsh/theme";
import { AppBar } from "./AppBar";

const systemHeader = platform.os === "ios" || platform.os === "android";

export interface ScreenProps {
  title: string;
  trailing?: JSX.Element;
  testID?: string;
  animation?: ScreenAnimation;
  iosZoomTransition?: string;
  popOnBack?: boolean;
  onBackPress?: () => void;
  /** A pushed page: the system tab bar leaves with the push and returns with the pop (iOS and Android). */
  hidesBottomBarWhenPushed?: boolean;
  /** The orientations the screen keeps while the page shows (iOS and Android); the app's own when left out. */
  orientations?: Orientation[];
  children?: JSX.Element;
}

/**
 * One page inside a `shadcn-nsh` `NavStack`. On iOS and Android the system navigation bar shows the title and
 * `trailing` (`headerRight`, `headerStyle`). On the desktops and the web the page's `header` is `AppBar`, whose
 * `TitleBar` drags and zooms the window and clears its controls; its back button shows while a page lies below and
 * leaves through the stack (`onBackPress`, then the pop `popOnBack` allows).
 */
export function Screen(props: ScreenProps) {
  const ios = () => {
    if (!props.orientations && !props.iosZoomTransition) return undefined;
    return {
      ...(props.orientations ? { supportedOrientations: props.orientations } : {}),
      ...(props.iosZoomTransition ? { zoomTransition: props.iosZoomTransition } : {}),
    };
  };
  return (
    <NavPage
      title={props.title}
      animation={props.animation}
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
      ios={ios()}
      android={props.orientations ? { supportedOrientations: props.orientations } : undefined}
      style={{ backgroundColor: colors.background }}
    >
      {props.children}
    </NavPage>
  );
}
