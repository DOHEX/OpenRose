import { cleanup, createAnimatedValue, effect, horizontalSizeClass, platform, reduceMotion, signal, Text, untracked, View, type JSX } from "nsh";
import { isAvailable as isDesktopAvailable, titleBar } from "nsh/desktop";
import { t } from "nsh/i18n";
import { isAvailable as isMobileAvailable, TabBar as SystemTabBar, type TabBarItem as SystemTabBarItem } from "nsh/mobile";
import { Icon } from "nsh-icon";
import { Activity, Headphones, SlidersHorizontal } from "nsh-icon-lucide";
import {
  NavStack,
  Pressable,
  Separator,
  SplitView,
  SplitViewSidebar,
} from "shadcn-nsh";
import { animate, colors, header, motion, surface } from "shadcn-nsh/theme";
import {
  activeStackDepth,
  activeTab,
  deviceStack,
  diagnosticsStack,
  selectTab,
  settingsStack,
  showingDevice,
  sidebarStack,
  tabs,
  type Tab,
} from "../nav";
import { tabBarBlur, tabBarBlurAvailable, tabBarStyle } from "../appearance";
import { AboutPage } from "../pages/About";
import { AppSettings } from "../pages/AppSettings";
import { DeviceHeaderActions, DeviceHome } from "../pages/DeviceHome";
import { DeviceListView } from "../pages/DeviceList";
import { Diagnostics } from "../pages/Diagnostics";
import { ScopeRestartButton } from "./ScopeRestart";
import { HandoffPairPage } from "../pages/HandoffPair";
import { FindSettingsPage, SoundSettingsPage, TouchSettingsPage, WearSettingsPage } from "../pages/MoreSettings";
import { model } from "../rose/store";
import { bottomBarInset, Screen, TabBar } from "../ui";
import { PhaseBadge } from "./PhaseBadge";

interface NavItem {
  id: Tab;
  label: string;
  icon: string;
  /** The SF Symbol of the native `UITabBar` (iOS only). */
  symbol: string;
}

function navItems(): NavItem[] {
  return [
    {
      id: "device",
      label: t("tab.device"),
      icon: Headphones,
      symbol: "headphones",
    },
    {
      id: "diagnostics",
      label: t("tab.diagnostics"),
      icon: Activity,
      symbol: "waveform.path.ecg",
    },
    {
      id: "settings",
      label: t("tab.settings"),
      icon: SlidersHorizontal,
      symbol: "slider.horizontal.3",
    },
  ];
}

/**
 * The sidebar's header on the desktops and the web: a borderless drag region on the sidebar's
 * chrome surface. Where the window places leading controls (macOS traffic lights, or a desktop
 * with left-side buttons), it stays clear of them without crowding a brand mark beside the
 * controls; elsewhere it carries the app's mark aligned to the nav list's leading spine.
 */
function SidebarHeader() {
  return (
    <View
      desktop={{ windowDrag: true }}
      style={{
        backgroundColor: surface("chrome").style.backgroundColor ?? colors.background,
      }}
    >
      <View
        class="flex-row items-center gap-2.5"
        style={{
          height: Math.max(44, isDesktopAvailable ? titleBar().height : 44),
          paddingLeft: 18,
          paddingRight: 12,
        }}
      >
        <If when={platform.os !== "macos" && (!isDesktopAvailable || titleBar().left === 0)}>
          <View class="size-5 items-center justify-center">
            <Icon icon={Headphones} size={20} class="text-primary" />
          </View>
          <Text class="min-w-0 flex-1 truncate text-sm font-semibold text-foreground">{t("app.name")}</Text>
        </If>
      </View>
    </View>
  );
}

/**
 * The Android sidebar's system header on the sidebar's chrome fill, so the column is one surface from the status bar
 * down (the theme's header sits on the page's fill, which left a black bar over the grey list).
 */
function sidebarHeaderStyle() {
  const fill = surface("chrome").style.backgroundColor;
  return { ...header.headerStyle, backgroundColor: typeof fill === "string" ? fill : colors.background };
}

/**
 * `px-2`; off iOS also the leading safe area: the sidebar is the window's leading edge, where a landscape phone's
 * camera cutout sits (UIKit's split view keeps its own columns clear).
 */
const sidebarListInsets =
  platform.os === "ios"
    ? { paddingLeft: 8, paddingRight: 8 }
    : ({ paddingLeft: "calc(env(safe-area-inset-left) + 8px)", paddingRight: 8 } as const);

/** The sidebar column at regular widths: the top-level tabs, and the shown device below them. */
function SidebarStack() {
  return (
    <NavStack state={sidebarStack} testID="stack-sidebar">
      {() => (
        <SplitViewSidebar
          testID="sidebar"
          title={t("app.name")}
          header={<SidebarHeader />}
          headerStyle={sidebarHeaderStyle()}
        >
          <View
            role="tablist"
            accessibilityLabel={t("tab.label")}
            class="flex-1 gap-1 py-2"
            style={sidebarListInsets}
          >
            <Each of={navItems()} key={(item) => item.id}>
              {(item) => {
                const selected = () => activeTab() === item().id;
                return (
                  <Pressable
                    testID={`nav-${item().id}`}
                    role="tab"
                    selected={selected()}
                    class="rounded-(--radius) px-2.5 py-2"
                    style={selected() ? { backgroundColor: colors.accent } : undefined}
                    onPress={() => selectTab(item().id)}
                  >
                    <View class="flex-row items-center gap-2.5">
                      <View class="size-5 items-center justify-center">
                        <Icon icon={item().icon} class={selected() ? "text-primary" : "text-muted-foreground"} />
                      </View>
                      <Text class={`text-sm font-medium ${selected() ? "text-primary" : "text-foreground"}`}>
                        {item().label}
                      </Text>
                    </View>
                  </Pressable>
                );
              }}
            </Each>
          </View>
          <If when={showingDevice()}>
            <Separator />
            <Pressable
              testID="sidebar-device"
              class="m-2 rounded-(--radius) px-2.5 py-2"
              onPress={() => selectTab("device")}
            >
              <View class="gap-1">
                <Text class="truncate text-xs font-medium text-foreground">
                  {model()?.displayName ?? t("app.name")}
                </Text>
                <View class="flex-row">
                  <PhaseBadge />
                </View>
              </View>
            </Pressable>
          </If>
        </SplitViewSidebar>
      )}
    </NavStack>
  );
}

/**
 * The iOS split's detail column: the active tab's stack alone. The split adopts the first stack it
 * finds in the column, so the other tabs' stacks are not mounted; their routes stay in `nav`.
 */
function DetailStack() {
  return (
    <View class="min-h-0 min-w-0 flex-1">
      <If when={activeTab() === "device"}>
        <DeviceStack />
      </If>
      <If when={activeTab() === "diagnostics"}>
        <DiagnosticsStack />
      </If>
      <If when={activeTab() === "settings"}>
        <SettingsStack />
      </If>
    </View>
  );
}

/**
 * The bottom tab bar at compact widths, under the root pages only. iOS: the system `UITabBar` floats over the stacks
 * and slides away with a push (`hidesBottomBarWhenPushed`). Android: the app's bar over the stacks in the look the user
 * picked (`tabBarStyle`: the floating capsule, which slides down on a push, by default); Material's system bar ignores
 * the theme. Desktops: the app's docked strip under the stacks.
 * Over the stacks, root pages pad their scroll end by the bar's height (`bottomBarInset`), since NSH leaves the
 * content's safe area as it is.
 */
function BottomBar() {
  const atRoot = () => activeStackDepth() <= 1;
  if (!isMobileAvailable) {
    return (
      <TabBar
        testID="tab-bar"
        variant="docked"
        accessibilityLabel={t("tab.label")}
        items={navItems()}
        selected={activeTab()}
        onSelect={selectTab}
        hidden={!atRoot()}
      />
    );
  }
  const height = signal(0);
  effect(() => bottomBarInset.set(atRoot() ? height() : 0));
  cleanup(() => bottomBarInset.set(0));
  return (
    <View
      class="absolute inset-x-0 bottom-0"
      style={{ pointerEvents: "box-none" }}
      onLayout={({ bounds }) => height.set(bounds.size.height)}
    >
      <If
        when={platform.os === "ios"}
        else={
          <TabBar
            testID="tab-bar"
            variant={tabBarStyle()}
            blur={tabBarBlurAvailable && tabBarBlur()}
            accessibilityLabel={t("tab.label")}
            items={navItems()}
            selected={activeTab()}
            onSelect={selectTab}
            hidden={!atRoot()}
          />
        }
      >
        <SystemTabBar
          testID="tab-bar"
          items={navItems().map((item): SystemTabBarItem => ({ title: item.label, icon: item.symbol }))}
          selectedIndex={tabs.indexOf(activeTab())}
          onChange={({ index }) => {
            const next = tabs[index];
            if (next) selectTab(next);
          }}
        />
      </If>
    </View>
  );
}

function DeviceStack() {
  const back = () => deviceStack.pop();
  return (
    <NavStack state={deviceStack} testID="stack-device">
      {(route) => {
        switch (route.id) {
          case "root":
            return (
              <Screen
                title={showingDevice() ? (model()?.displayName ?? t("app.name")) : t("tab.device")}
                trailing={showingDevice() ? <DeviceHeaderActions /> : undefined}
              >
                <If when={showingDevice()} else={<DeviceListView />}>
                  <DeviceHome />
                </If>
              </Screen>
            );
          case "devices":
            return (
              <Screen onBack={back} hidesBottomBarWhenPushed title={t("list.switchTitle")}>
                <DeviceListView />
              </Screen>
            );
          case "touch":
            return (
              <Screen onBack={back} hidesBottomBarWhenPushed title={t("more.touch")}>
                <TouchSettingsPage />
              </Screen>
            );
          case "sound":
            return (
              <Screen onBack={back} hidesBottomBarWhenPushed title={t("more.sound")}>
                <SoundSettingsPage />
              </Screen>
            );
          case "wear":
            return (
              <Screen onBack={back} hidesBottomBarWhenPushed title={t("more.wear")}>
                <WearSettingsPage />
              </Screen>
            );
          case "find":
            return (
              <Screen onBack={back} hidesBottomBarWhenPushed title={t("more.find")}>
                <FindSettingsPage />
              </Screen>
            );
        }
      }}
    </NavStack>
  );
}

function DiagnosticsStack() {
  return (
    <NavStack state={diagnosticsStack} testID="stack-diagnostics">
      {() => (
        <Screen title={t("tab.diagnostics")}>
          <Diagnostics />
        </Screen>
      )}
    </NavStack>
  );
}

function SettingsStack() {
  return (
    <NavStack state={settingsStack} testID="stack-settings">
      {(route) => {
        switch (route.id) {
          case "root":
            return (
              <Screen
                title={t("settings.title")}
                trailing={platform.os === "android" ? <ScopeRestartButton /> : undefined}
              >
                <AppSettings />
              </Screen>
            );
          case "pair":
            return (
              <Screen onBack={() => settingsStack.pop()} hidesBottomBarWhenPushed title={t("handoff.pairTitle")}>
                <HandoffPairPage />
              </Screen>
            );
          case "about":
            return (
              <Screen onBack={() => settingsStack.pop()} hidesBottomBarWhenPushed title={t("about.title")}>
                <AboutPage />
              </Screen>
            );
        }
      }}
    </NavStack>
  );
}

/**
 * One tab's stack, stacked over the others. The tab coming in rises to the top and fades in (`motion.default`) over
 * the one going out, which stays as it was under it and leaves layout (`display: none`) once covered, keeping its
 * pages' state. Reduced motion swaps at once.
 */
function TabLayer(props: { tab: Tab; children?: JSX.Element }) {
  const active = () => activeTab() === props.tab;
  const initial = untracked(active);
  const fade = createAnimatedValue(initial ? 1 : 0);
  const present = signal(initial);
  let shown = initial;
  effect(() => {
    const on = active();
    if (on === shown) return;
    shown = on;
    if (on) {
      fade.set(0);
      present.set(true);
      void animate(fade, 1, motion.default);
      return;
    }
    // Under the incoming tab until it has faded in.
    const id = setTimeout(() => {
      if (!untracked(active)) present.set(false);
    }, reduceMotion() ? 0 : motion.default.duration);
    cleanup(() => clearTimeout(id));
  });
  return (
    <View
      class="absolute inset-0"
      accessibilityElementsHidden={!active()}
      style={{
        display: present() ? "flex" : "none",
        zIndex: active() ? 1 : 0,
        pointerEvents: active() ? "auto" : "none",
        opacity: fade,
      }}
    >
      {props.children}
    </View>
  );
}

/** Every tab's stack stays mounted (`TabLayer`); switching cross-fades between them. */
function TabStacks() {
  return (
    <View class="min-h-0 min-w-0 flex-1">
      <TabLayer tab="device">
        <DeviceStack />
      </TabLayer>
      <TabLayer tab="diagnostics">
        <DiagnosticsStack />
      </TabLayer>
      <TabLayer tab="settings">
        <SettingsStack />
      </TabLayer>
    </View>
  );
}

/** Compact widths: the tab stacks over a bottom tab bar. */
function CompactShell() {
  return (
    <View class="flex-1 bg-background">
      <TabStacks />
      <BottomBar />
    </View>
  );
}

/**
 * Adaptive application shell. Regular widths (≥600pt): the sidebar beside the tabs in a `SplitView`,
 * `UISplitViewController` on iOS, resizable columns elsewhere. Compact widths: the tab stacks over a
 * bottom tab bar.
 */
export function AppShell() {
  return (
    <If when={horizontalSizeClass() === "regular"} else={<CompactShell />}>
      <SplitView
        class="flex-1 bg-background"
        sidebar={<SidebarStack />}
        detail={platform.os === "ios" ? <DetailStack /> : <TabStacks />}
      />
    </If>
  );
}
