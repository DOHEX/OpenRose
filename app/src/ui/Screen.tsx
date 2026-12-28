import {
  context,
  platform,
  safeArea,
  safeAreaInsets,
  View,
  type Accessor,
  type JSX,
  type ScreenAnimation,
} from "nsh";
import { t } from "nsh/i18n";
import { NavPage } from "shadcn-nsh";
import { colors, header, stroke } from "shadcn-nsh/theme";
import { barBlur, barBlurAvailable } from "../appearance";
import { AppBar } from "./AppBar";
import { frostedChromeStyle } from "./blur";

/** The screen orientations a page allows while it shows, as `supportedOrientations` names them. */
export type Orientation = "portrait" | "portrait-upside-down" | "landscape" | "landscape-left" | "landscape-right";

const systemHeader = platform.os === "ios" || platform.os === "android";

/** Android's Material toolbar height below the status bar, in dp (`nsh-platform-android` `header_heights`). */
const ANDROID_HEADER_HEIGHT = 56;

const zeroInset: Accessor<number> = () => 0;
const TopBarInsetContext = context<Accessor<number>>(zeroInset);

/**
 * The height of a translucent blurred Android top bar covering the top of the current `Screen` (status bar plus
 * toolbar, in points), or `0` when the header is opaque. Call it while a component runs.
 */
export const useTopBarInset = (): Accessor<number> => TopBarInsetContext();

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
  /**
   * Whether Android's system top bar blurs scrolling content behind it when bar blur is enabled (default `true`).
   * Set to `false` on full-screen camera or surface views that should stay below an opaque bar.
   */
  blurHeader?: boolean;
  children?: JSX.Element;
}

/**
 * One page inside a `shadcn-nsh` `NavStack`. On iOS and Android the system navigation bar shows the title and
 * `trailing` (`headerRight`, `headerStyle`). On Android 12+ when bar blur is on (and `blurHeader` is not `false`),
 * the system toolbar becomes transparent over a frosted `backdropFilter` surface inside the screen's root, and its
 * height is exposed through `useTopBarInset()`. On the desktops and the web the page's `header` is `AppBar`, whose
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
  const blur = () => barBlurAvailable && barBlur() && props.blurHeader !== false;
  return (
    <NavPage
      title={props.title}
      animation={props.animation}
      headerTransparent={blur()}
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
      {barBlurAvailable ? <ScreenBody blur={blur}>{props.children}</ScreenBody> : props.children}
    </NavPage>
  );
}

/**
 * Wraps an Android 12+ screen's children inside `NavPage` so `safeAreaInsets()` reads the screen's own reported header
 * height, provides `useTopBarInset()`, and paints the frosted `backdropFilter` surface over the content and beneath
 * the transparent native toolbar. Keeping an opaque `View` inside the screen's root box also lets Android's `Backdrop`
 * stop recording at this screen and skip re-recording while idle.
 */
function ScreenBody(props: { blur: Accessor<boolean>; children?: JSX.Element }) {
  const insets = safeAreaInsets();
  const headerHeight = () => {
    const top = insets().top;
    return top > 0 ? top : safeArea().top + ANDROID_HEADER_HEIGHT;
  };
  const topInset = () => (props.blur() ? headerHeight() : 0);
  const material = frostedChromeStyle;
  return (
    <TopBarInsetContext.Provider value={topInset}>
      <View class="flex-1" style={{ backgroundColor: colors.background }}>
        {props.children}
        <If when={props.blur()}>
          <View
            testID="header-backdrop"
            style={{
              position: "absolute",
              top: 0,
              left: 0,
              right: 0,
              height: headerHeight(),
              pointerEvents: "none",
              ...material(),
              borderBottomWidth: stroke.hairline,
              borderBottomColor: colors.line,
            }}
          />
        </If>
      </View>
    </TopBarInsetContext.Provider>
  );
}
