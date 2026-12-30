import { platform, View, type JSX, type ScreenAnimation } from "nsh";
import { NavPage } from "nsh/base";
import { t } from "nsh/i18n";
import { IconButton, ScrollSync, Tooltip, TopAppBar } from "nsh-miuix";
import { colors } from "../app/theme";
import { AppBar } from "./AppBar";
import { PageInsetsContext, ShellLayoutContext } from "./Page";

/** The screen orientations a page allows while it shows, as `supportedOrientations` names them. */
export type Orientation = "portrait" | "portrait-upside-down" | "landscape" | "landscape-left" | "landscape-right";

const isMobileOS = platform.os === "ios" || platform.os === "android";
const LARGE_TOP_BAR_INSET = 102;
const COMPACT_TOP_BAR_INSET = 56;

export interface ScreenProps {
  title: string;
  onBack?: () => void;
  trailing?: JSX.Element;
  testID?: string;
  animation?: ScreenAnimation;
  iosZoomTransition?: string;
  popOnBack?: boolean;
  onBackPress?: () => void;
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
  const shell = ShellLayoutContext();
  const isRoot = !props.onBack;
  const ios = () => {
    if (!props.orientations && !props.iosZoomTransition) return undefined;
    return {
      ...(props.orientations ? { supportedOrientations: props.orientations } : {}),
      ...(props.iosZoomTransition ? { zoomTransition: props.iosZoomTransition } : {}),
    };
  };
  if (isMobileOS) {
    const overlay = props.overlayHeader ?? true;
    const isLarge = overlay && isRoot;
    const backButton = props.onBack ? (
      <Tooltip
        trigger={
          <IconButton
            icon="Back"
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
        popOnBack={props.popOnBack}
        onBackPress={props.onBackPress}
        ios={ios()}
        android={props.orientations ? { supportedOrientations: props.orientations } : undefined}
        style={{ backgroundColor: colors.background }}
      >
        <If when={shell.topCapsuleShown() && !isRoot}>
          <View
            testID="screen-a11y-title"
            role="header"
            accessibilityLabel={props.title}
            class="pointer-events-none absolute left-0 top-0 size-px overflow-hidden"
          />
        </If>
        <If
          when={overlay}
          else={
            <View class="min-h-0 min-w-0 flex-1 flex-col">
              <TopAppBar
                title={shell.topCapsuleShown() && !isRoot ? "" : props.title}
                glass={false}
                hideTitle={shell.topCapsuleShown()}
                navigation={backButton}
                actions={props.trailing}
              />
              <View class="min-h-0 min-w-0 flex-1">
                <PageInsetsContext.Provider value={{ top: 0, isRoot }}>{props.children}</PageInsetsContext.Provider>
              </View>
            </View>
          }
        >
          <ScrollSync>
            <PageInsetsContext.Provider
              value={{ top: isLarge ? LARGE_TOP_BAR_INSET : COMPACT_TOP_BAR_INSET, isRoot }}
            >
              {props.children}
            </PageInsetsContext.Provider>
            <View class="absolute inset-x-0 top-0" style={{ pointerEvents: "box-none" }}>
              <TopAppBar
                title={shell.topCapsuleShown() && !isRoot ? "" : props.title}
                large={isLarge}
                hideTitle={shell.topCapsuleShown()}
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
      popOnBack={props.popOnBack}
      onBackPress={props.onBackPress}
      ios={ios()}
      android={props.orientations ? { supportedOrientations: props.orientations } : undefined}
      style={{ backgroundColor: colors.background }}
    >
      <ScrollSync>
        <PageInsetsContext.Provider value={{ top: 0, isRoot }}>{props.children}</PageInsetsContext.Provider>
      </ScrollSync>
    </NavPage>
  );
}
