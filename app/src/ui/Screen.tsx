import { platform, View, type JSX, type ScreenAnimation } from "nsh";
import { NavPage } from "nsh/base";
import { t } from "nsh/i18n";
import { IconButton, ScrollSync, Tooltip, TopAppBar } from "nsh-miuix";
import { colors } from "../theme";
import { AppBar } from "./AppBar";
import { PageInsetsContext, topCapsuleShown } from "./Page";

/** The screen orientations a page allows while it shows, as `supportedOrientations` names them. */
export type Orientation = "portrait" | "portrait-upside-down" | "landscape" | "landscape-left" | "landscape-right";

const isMobileOS = platform.os === "ios" || platform.os === "android";
const LARGE_TOP_BAR_INSET = 98;
const COMPACT_TOP_BAR_INSET = 52;

export interface ScreenProps {
  title: string;
  onBack?: () => void;
  trailing?: JSX.Element;
  testID?: string;
  animation?: ScreenAnimation;
  iosZoomTransition?: string;
  popOnBack?: boolean;
  onBackPress?: () => void;
  /** A pushed page: the system tab bar leaves with the push and returns with the pop (iOS and Android). */
  hidesBottomBarWhenPushed?: boolean;
  /** Overlays Miuix `TopAppBar` over a scrolling `Page` on mobile (true by default; set false for lists/camera). */
  overlayHeader?: boolean;
  /** The orientations the screen keeps while the page shows (iOS and Android); the app's own when left out. */
  orientations?: Orientation[];
  children?: JSX.Element;
}

/**
 * One page inside a `NavStack`. On desktops and web `AppBar` sits in `NavPage`'s `header` slot to integrate window
 * dragging and controls. On iOS and Android `headerVisible={false}` keeps native predictive back and swipe back while
 * rendering Miuix `ScrollSync` + `TopAppBar` (collapsing large title on roots, progressive frosted blur on scroll).
 */
export function Screen(props: ScreenProps) {
  const ios = () => {
    if (!props.orientations && !props.iosZoomTransition) return undefined;
    return {
      ...(props.orientations ? { supportedOrientations: props.orientations } : {}),
      ...(props.iosZoomTransition ? { zoomTransition: props.iosZoomTransition } : {}),
    };
  };
  if (isMobileOS) {
    const overlay = props.overlayHeader ?? true;
    const isLarge = overlay && !props.onBack;
    const backButton = props.onBack ? (
      <Tooltip
        trigger={
          <IconButton
            icon="Back"
            size="md"
            accessibilityLabel={t("back")}
            onPress={props.onBack}
            testID="back"
          />
        }
      >
        {t("back")}
      </Tooltip>
    ) : undefined;
    return (
      <NavPage
        title={props.title}
        headerVisible={false}
        animation={props.animation}
        testID={props.testID}
        hidesBottomBarWhenPushed={props.hidesBottomBarWhenPushed}
        popOnBack={props.popOnBack}
        onBackPress={props.onBackPress}
        ios={ios()}
        android={props.orientations ? { supportedOrientations: props.orientations } : undefined}
        style={{ backgroundColor: colors.background }}
      >
        <If
          when={overlay}
          else={
            <View class="min-h-0 min-w-0 flex-1 flex-col">
              <TopAppBar
                title={props.title}
                large={false}
                glass={false}
                hideTitle={topCapsuleShown() && !props.onBack}
                navigation={backButton}
                actions={props.trailing}
              />
              <View class="min-h-0 min-w-0 flex-1">{props.children}</View>
            </View>
          }
        >
          <ScrollSync>
            <PageInsetsContext.Provider
              value={{ topInset: isLarge ? LARGE_TOP_BAR_INSET : COMPACT_TOP_BAR_INSET, usesScrollSync: true }}
            >
              {props.children}
            </PageInsetsContext.Provider>
            <View class="absolute inset-x-0 top-0" style={{ pointerEvents: "box-none" }}>
              <TopAppBar
                title={props.title}
                large={isLarge}
                glass
                progressiveBlur
                hideTitle={topCapsuleShown() && !props.onBack}
                navigation={backButton}
                actions={props.trailing}
              />
            </View>
          </ScrollSync>
        </If>
      </NavPage>
    );
  }
  return (
    <NavPage
      title={props.title}
      animation={props.animation}
      header={
        <AppBar
          title={props.title}
          onBack={props.onBack}
          backLabel={t("back")}
          trailing={props.trailing}
        />
      }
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
