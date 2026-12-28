import { cleanup, createAnimatedValue, effect, horizontalSizeClass, linkedSignal, platform, reduceMotion, signal, Text, untracked, View, windowSize, type JSX } from "nsh";
import { isAvailable as isDesktopAvailable, titleBar } from "nsh/desktop";
import { t } from "nsh/i18n";
import { isAvailable as isMobileAvailable, TabBar as SystemTabBar, type TabBarItem as SystemTabBarItem } from "nsh/mobile";
import { Icon } from "nsh-icon";
import { Activity, Headphones, SlidersHorizontal } from "nsh-icon-lucide";
import {
  NavStack,
  Pressable,
  ResizablePanel,
  ResizablePanelGroup,
  Separator,
  TitleBar,
} from "shadcn-nsh";
import { animate, colors, motion, resolveSurface } from "shadcn-nsh/theme";
import {
  activeStackDepth,
  activeTab,
  closeScanPair,
  deviceStack,
  diagnosticsStack,
  selectTab,
  settingsStack,
  showingDevice,
  tabs,
  type Tab,
} from "../nav";
import { barBlur, barBlurAvailable, tabBarStyle } from "../appearance";
import { AboutPage } from "../pages/About";
import { AppSettings } from "../pages/AppSettings";
import { DeviceHeaderActions, DeviceHome } from "../pages/DeviceHome";
import { DeviceListView } from "../pages/DeviceList";
import { Diagnostics, DiagnosticsLog, DiagnosticsLogActions } from "../pages/Diagnostics";
import { ScopeRestartButton } from "./ScopeRestart";
import { HandoffPairPage } from "../pages/HandoffPair";
import { ScanPairPage } from "../pages/ScanPair";
import { HyperosSettingsPage } from "../pages/HyperosSettings";
import { FindSettingsPage, SoundSettingsPage, TouchSettingsPage, WearSettingsPage } from "../pages/MoreSettings";
import { deliverPairCode, handoffHeadphoneName } from "../rose/handoff";
import { RemoteDevicePage } from "../pages/RemoteDevice";
import { model, state } from "../rose/store";
import { Screen, setBottomBarInset, TabBar, type Orientation } from "../ui";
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
 * The sidebar's header on the desktops and the web: a borderless title bar (`TitleBar`: drag, double-click zoom) on
 * the sidebar's chrome surface. Where the window places leading controls (macOS traffic lights, or a desktop with
 * left-side buttons), it stays clear of them without crowding a brand mark beside the controls; elsewhere it carries
 * the app's mark aligned to the nav list's leading spine.
 */
function SidebarHeader() {
  const mark = (
    <If when={platform.os !== "macos" && (!isDesktopAvailable || titleBar().left === 0)}>
      <View class="size-5 items-center justify-center">
        <Icon icon={Headphones} size={20} class="text-primary" />
      </View>
      <Text class="min-w-0 flex-1 truncate text-sm font-semibold text-foreground">{t("app.name")}</Text>
    </If>
  );
  if (isDesktopAvailable)
    return (
      <TitleBar
        style={{ minHeight: 44, backgroundColor: "transparent", borderBottomWidth: 0 }}
        contentStyle={{ gap: 10, paddingLeft: 18, paddingRight: 12 }}
      >
        {mark}
      </TitleBar>
    );
  return (
    <View class="pt-[env(safe-area-inset-top)]">
      <View
        class="flex-row items-center gap-2.5"
        style={{ height: 44, paddingLeft: "calc(env(safe-area-inset-left) + 18px)", paddingRight: 12 }}
      >
        {mark}
      </View>
    </View>
  );
}

/** `px-2`, plus the leading safe area so landscape phones keep clear of a camera cutout. */
const sidebarListInsets = {
  paddingLeft: "calc(env(safe-area-inset-left) + 8px)",
  paddingRight: 8,
} as const;

/** The sidebar column at regular widths: the top-level tabs, and the shown device below them. */
function Sidebar() {
  return (
    <View
      testID="sidebar"
      class="flex-1"
      style={{
        backgroundColor: resolveSurface({ layer: "chrome", part: "sidebar" }).style.backgroundColor ?? colors.background,
        paddingBottom: isDesktopAvailable ? 0 : "env(safe-area-inset-bottom)",
      }}
    >
      <SidebarHeader />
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
                accessibilityState={{ selected: selected() }}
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
          style={{ marginLeft: "calc(env(safe-area-inset-left) + 8px)" }}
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
    </View>
  );
}


/**
 * The bottom tab bar at compact widths, under the root pages only. iOS: the system `UITabBar` floats over the stacks
 * and slides away with a push (`hidesBottomBarWhenPushed`). Android: the app's bar over the stacks in the look the user
 * picked (`tabBarStyle`: the floating capsule, which slides down on a push, by default, or the docked strip). Desktops:
 * the app's docked strip under the stacks.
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
  setBottomBarInset(() => (atRoot() ? height() : 0));
  cleanup(() => setBottomBarInset(() => 0));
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
            blur={barBlurAvailable && barBlur()}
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
              <Screen hidesBottomBarWhenPushed title={t("list.switchTitle")}>
                <DeviceListView />
              </Screen>
            );
          case "touch":
            return (
              <Screen hidesBottomBarWhenPushed title={t("more.touch")}>
                <TouchSettingsPage />
              </Screen>
            );
          case "sound":
            return (
              <Screen hidesBottomBarWhenPushed title={t("more.sound")}>
                <SoundSettingsPage />
              </Screen>
            );
          case "wear":
            return (
              <Screen hidesBottomBarWhenPushed title={t("more.wear")}>
                <WearSettingsPage />
              </Screen>
            );
          case "find":
            return (
              <Screen hidesBottomBarWhenPushed title={t("more.find")}>
                <FindSettingsPage />
              </Screen>
            );
          case "remote":
            return (
              <Screen
                hidesBottomBarWhenPushed
                animation="shared"
                iosZoomTransition="handoff-remote"
                title={handoffHeadphoneName(state().handoff) ?? t("remote.title")}
              >
                <RemoteDevicePage />
              </Screen>
            );
          case "hyperos":
            return (
              <Screen hidesBottomBarWhenPushed title={t("hyperos.title")}>
                <HyperosSettingsPage />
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
      {(route) => {
        switch (route.id) {
          case "root":
            return (
              <Screen title={t("tab.diagnostics")}>
                <Diagnostics />
              </Screen>
            );
          case "log":
            return (
              <Screen hidesBottomBarWhenPushed title={t("diag.log")} trailing={<DiagnosticsLogActions />}>
                <DiagnosticsLog />
              </Screen>
            );
        }
      }}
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
                trailing={platform.os === "android" && activeTab() === "settings" ? <ScopeRestartButton /> : undefined}
              >
                <AppSettings />
              </Screen>
            );
          case "pair":
            return (
              <Screen hidesBottomBarWhenPushed title={t("handoff.pairTitle")}>
                <HandoffPairPage />
              </Screen>
            );
          case "scanPair":
            return (
              <Screen
                hidesBottomBarWhenPushed
                blurHeader={false}
                title={t("handoff.scanTitle")}
                orientations={untracked(heldOrientation)}
              >
                <ScanPairPage
                  onCode={(code) => {
                    deliverPairCode(code);
                    closeScanPair();
                  }}
                  onClose={closeScanPair}
                />
              </Screen>
            );
          case "about":
            return (
              <Screen hidesBottomBarWhenPushed title={t("about.title")}>
                <AboutPage />
              </Screen>
            );
        }
      }}
    </NavStack>
  );
}

/**
 * One tab's stack, stacked over the others. The tab coming in rises to the top and fades in (`motion.base`) over
 * the one going out, which stays as it was under it and leaves layout (`display: none`) once covered, keeping its
 * pages' state. Reduced motion swaps at once.
 */
function TabLayer(props: { tab: Tab; children?: JSX.Element }) {
  const active = () => activeTab() === props.tab;
  const initial = untracked(active);
  const fade = createAnimatedValue(initial ? 1 : 0);
  let shown = initial;
  const present = linkedSignal(() => active() || (shown && !reduceMotion()));
  effect(() => {
    const on = active();
    if (on === shown) return;
    shown = on;
    if (on) {
      fade.set(0);
      void animate(fade, 1, motion.base);
      return;
    }
    if (reduceMotion()) return;
    const id = setTimeout(() => {
      if (!untracked(active)) present.set(false);
    }, motion.base.duration);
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
 * Adaptive application shell. Regular widths (≥600pt): a resizable sidebar (220pt default, 180–320pt) beside the tabs
 * via `ResizablePanelGroup` rather than `SplitView` (the sidebar is a flat tab list without a `NavStack`, and keeping
 * every tab's stack mounted for cross-fading does not fit `SplitView`'s single-stack detail column on iOS or its
 * sidebar toolbar on Android). Compact widths: the tab stacks over a bottom tab bar.
 */
export function AppShell() {
  return (
    <If when={horizontalSizeClass() === "regular"} else={<CompactShell />}>
      <ResizablePanelGroup class="flex-1 bg-background">
        <ResizablePanel size={220} minSize={180} maxSize={320} fixed>
          <Sidebar />
        </ResizablePanel>
        <ResizablePanel>
          <TabStacks />
        </ResizablePanel>
      </ResizablePanelGroup>
    </If>
  );
}

/**
 * On a phone, the orientation the window has as a page opens, kept while it shows: the camera's preview does not turn
 * under the user, and nothing turns on the way in or out (HyperOS animates every turn, `docs/hardware-log.md`). Larger
 * windows turn as the app's other pages do.
 */
function heldOrientation(): Orientation[] | undefined {
  const { width, height } = windowSize();
  if (Math.min(width, height) >= 600) return undefined;
  return width > height ? ["landscape"] : ["portrait"];
}
