import {
  cleanup,
  createAnimatedValue,
  effect,
  horizontalSizeClass,
  keymap,
  linkedSignal,
  platform,
  reduceMotion,
  signal,
  untracked,
  View,
  windowSize,
  type JSX,
} from "nsh";
import { NavStack, TitleBar } from "nsh/base";
import { isAvailable as isDesktopAvailable, titleBar } from "nsh/desktop";
import { t } from "nsh/i18n";
import {
  BasicComponent,
  HorizontalDivider,
  Icon as MiuixIcon,
  IconButton,
  MiuixText,
  NavigationRail,
  NavigationRailItem,
  Scaffold,
  Tooltip,
  TopNavigationCapsule,
} from "nsh-miuix";
import { blurEnabled, tabBarStyle } from "../state/appearance";
import {
  activeStackDepth,
  activeTab,
  closeScanPair,
  deviceStack,
  diagnosticsStack,
  selectTab,
  settingsStack,
  showingDevice,
  type Tab,
} from "./nav";
import { AboutPage } from "../pages/About";
import { AppSettings } from "../pages/settings/AppSettings";
import { DeviceHeaderActions, DeviceHome } from "../pages/DeviceHome";
import { DeviceListView } from "../pages/DeviceList";
import { Diagnostics, DiagnosticsLog, DiagnosticsLogActions } from "../pages/Diagnostics";
import { HandoffPairPage } from "../pages/HandoffPair";
import { HyperosSettingsPage } from "../pages/HyperosSettings";
import { FindSettingsPage, SoundSettingsPage, TouchSettingsPage, WearSettingsPage } from "../pages/MoreSettings";
import { RemoteDevicePage } from "../pages/RemoteDevice";
import { ScanPairPage } from "../pages/ScanPair";
import { deliverPairCode, handoffHeadphoneName } from "../rose/handoff";
import { model, state } from "../rose/store";
import {
  ConfirmHost,
  FLOATING_BAR_INSET,
  motion,
  RAIL_CLEARANCE,
  Screen,
  ShellLayoutContext,
  TabBar,
  type Orientation,
  type ShellLayout,
} from "../ui";
import { PhaseBadge } from "../components/PhaseBadge";
import { ScopeRestartButton } from "../pages/settings/ScopeRestart";

interface NavItem {
  id: Tab;
  label: string;
  icon: string;
}

function navItems(): NavItem[] {
  return [
    {
      id: "device",
      label: t("tab.device"),
      icon: "BluetoothHeadphones",
    },
    {
      id: "diagnostics",
      label: t("tab.diagnostics"),
      icon: "Activity",
    },
    {
      id: "settings",
      label: t("tab.settings"),
      icon: "Settings",
    },
  ];
}

function SidebarHeader(props: { onCollapse: () => void }) {
  const hasLeadingControls = () => platform.os === "macos" || (isDesktopAvailable && titleBar().left > 0);
  const collapseLabel = () =>
    isDesktopAvailable ? `${t("sidebar.collapse")} (${keymap.label("mod+\\")})` : t("sidebar.collapse");
  const collapseButton = (
    <Tooltip
      trigger={
        <IconButton
          testID="sidebar-collapse"
          icon="TopNavigation"
          size="sm"
          iconSize={24}
          accessibilityLabel={t("sidebar.collapse")}
          onPress={props.onCollapse}
        />
      }
    >
      {collapseLabel()}
    </Tooltip>
  );
  const rowContent = (
    <If
      when={!hasLeadingControls()}
      else={
        <>
          <View class="flex-1" />
          {collapseButton}
        </>
      }
    >
      {collapseButton}
      <MiuixText textType="title4" weight="semibold" class="min-w-0 flex-1 truncate">
        {t("app.name")}
      </MiuixText>
    </If>
  );
  if (isDesktopAvailable)
    return (
      <TitleBar class="shrink-0 flex-row items-center" style={{ minHeight: 36, backgroundColor: "transparent" }}>
        <View class={`min-w-0 flex-1 flex-row items-center gap-2.5 ${hasLeadingControls() ? "pr-2.5" : "px-2.5"}`}>
          {rowContent}
        </View>
      </TitleBar>
    );
  return (
    <View class="shrink-0 flex-row items-center gap-2 px-2" style={{ height: 40 }}>
      {rowContent}
    </View>
  );
}

function SidebarDeviceFooter() {
  const canReturn = () => activeTab() !== "device" || activeStackDepth() > 1;
  const deviceName = () => model()?.displayName ?? t("app.name");
  return (
    <If when={showingDevice()}>
      <View class="gap-1 pt-1">
        <HorizontalDivider inset={14} />
        <View class="overflow-hidden rounded-(--radius-sm)">
          <If
            when={canReturn()}
            else={
              <BasicComponent
                testID="sidebar-device"
                interactive={false}
                title={deviceName()}
                endAction={<PhaseBadge />}
              />
            }
          >
            <BasicComponent
              testID="sidebar-device"
              role="button"
              interactive
              title={deviceName()}
              accessibilityLabel={`${deviceName()}, ${t("sidebar.openDevice")}`}
              endAction={
                <View class="flex-row items-center gap-1.5">
                  <PhaseBadge />
                  <MiuixIcon name="Next" size="xs" class="text-muted-foreground" />
                </View>
              }
              onPress={() => selectTab("device")}
            />
          </If>
        </View>
      </View>
    </If>
  );
}

function DeviceStack() {
  return (
    <NavStack state={deviceStack} testID="stack-device" class="size-full">
      {(route, index) => {
        const back = () => (index() > 0 ? () => deviceStack.pop() : undefined);
        switch (route.id) {
          case "root":
            return (
              <Screen
                title={showingDevice() ? (model()?.displayName ?? t("app.name")) : t("tab.device")}
                onBack={back()}
                trailing={showingDevice() ? <DeviceHeaderActions /> : undefined}
              >
                <If when={showingDevice()} else={<DeviceListView />}>
                  <DeviceHome />
                </If>
              </Screen>
            );
          case "devices":
            return (
              <Screen title={t("list.switchTitle")} onBack={back()}>
                <DeviceListView />
              </Screen>
            );
          case "touch":
            return (
              <Screen title={t("more.touch")} onBack={back()}>
                <TouchSettingsPage />
              </Screen>
            );
          case "sound":
            return (
              <Screen title={t("more.sound")} onBack={back()}>
                <SoundSettingsPage />
              </Screen>
            );
          case "wear":
            return (
              <Screen title={t("more.wear")} onBack={back()}>
                <WearSettingsPage />
              </Screen>
            );
          case "find":
            return (
              <Screen title={t("more.find")} onBack={back()}>
                <FindSettingsPage />
              </Screen>
            );
          case "remote":
            return (
              <Screen
                animation="shared"
                iosZoomTransition="handoff-remote"
                title={handoffHeadphoneName(state().handoff) ?? t("remote.title")}
                onBack={back()}
              >
                <RemoteDevicePage />
              </Screen>
            );
          case "hyperos":
            return (
              <Screen title={t("hyperos.title")} onBack={back()}>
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
    <NavStack state={diagnosticsStack} testID="stack-diagnostics" class="size-full">
      {(route, index) => {
        const back = () => (index() > 0 ? () => diagnosticsStack.pop() : undefined);
        switch (route.id) {
          case "root":
            return (
              <Screen title={t("tab.diagnostics")} onBack={back()}>
                <Diagnostics />
              </Screen>
            );
          case "log":
            return (
              <Screen
                overlayHeader={false}
                title={t("diag.log")}
                onBack={back()}
                trailing={<DiagnosticsLogActions />}
              >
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
    <NavStack state={settingsStack} testID="stack-settings" class="size-full">
      {(route, index) => {
        const back = () => (index() > 0 ? () => settingsStack.pop() : undefined);
        switch (route.id) {
          case "root":
            return (
              <Screen
                title={t("settings.title")}
                onBack={back()}
                trailing={platform.os === "android" && activeTab() === "settings" ? <ScopeRestartButton /> : undefined}
              >
                <AppSettings />
              </Screen>
            );
          case "pair":
            return (
              <Screen title={t("handoff.pairTitle")} onBack={back()}>
                <HandoffPairPage />
              </Screen>
            );
          case "scanPair":
            return (
              <Screen
                overlayHeader={false}
                title={t("handoff.scanTitle")}
                onBack={back()}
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
              <Screen title={t("about.title")} onBack={back()}>
                <AboutPage />
              </Screen>
            );
        }
      }}
    </NavStack>
  );
}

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
      if (reduceMotion()) {
        fade.set(1);
        return;
      }
      fade.set(0);
      void fade.timing(1, { duration: motion.duration.base, easing: "easeOut" });
      return;
    }
    if (reduceMotion()) return;
    const id = setTimeout(() => {
      if (!untracked(active)) present.set(false);
    }, motion.duration.base);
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

function TabStacks(props: { onBodyWidth: (width: number) => void }) {
  return (
    <View
      class="min-h-0 min-w-0 flex-1"
      onLayout={({ bounds }) => {
        if (bounds.size.width > 0) props.onBodyWidth(bounds.size.width);
      }}
    >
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

/**
 * Single persistent adaptive Miuix `Scaffold` across all platforms and window sizes. Regular widths (≥600pt) float a
 * 250pt OS4 frosted glass `NavigationRail` over the mounted tab stacks, collapsible into a centered
 * `TopNavigationCapsule`. Compact widths show the Miuix `NavigationBar` (`TabBar`) in `Scaffold`'s `bottomBar` slot,
 * floating or docked according to `tabBarStyle`.
 */
export function AppShell(props: { overlay?: () => JSX.Element } = {}) {
  const isRegular = () => horizontalSizeClass() === "regular";
  const railExpanded = signal(true);
  const bodyWidth = signal<number | null>(null);
  const atRoot = () => activeStackDepth() <= 1;
  const floating = () => tabBarStyle() === "floating";

  const recordBodyWidth = (width: number) => {
    if (untracked(bodyWidth) !== width) bodyWidth.set(width);
  };

  const railInset = () => (isRegular() && railExpanded() && blurEnabled() ? RAIL_CLEARANCE : 0);
  const floatingBarInset = () => (!isRegular() && floating() ? FLOATING_BAR_INSET : 0);
  const shellLayout: ShellLayout = {
    railInset,
    paneWidth: () => {
      const measured = bodyWidth();
      if (measured !== null) return Math.max(0, measured - railInset());
      return Math.max(0, windowSize().width - (isRegular() && railExpanded() ? RAIL_CLEARANCE : 0));
    },
    floatingBarInset,
    activeBottomBarInset: () => (atRoot() ? floatingBarInset() : 0),
    dockedBottomBarShown: () => !isRegular() && atRoot() && !floating(),
    topCapsuleShown: () => isRegular() && !railExpanded(),
  };

  if (isDesktopAvailable) {
    cleanup(
      keymap.bind({
        "mod+\\": () => {
          if (isRegular()) railExpanded.update((open) => !open);
        },
        "mod+1": () => selectTab("device"),
        "mod+2": () => selectTab("diagnostics"),
        "mod+3": () => selectTab("settings"),
      }),
    );
  }

  return (
    <ShellLayoutContext.Provider value={shellLayout}>
      <Scaffold
        floatingNavigationRail={blurEnabled()}
        showNavigationRail={isRegular() && railExpanded()}
        showTopCapsule={isRegular() && !railExpanded()}
        navigationRail={
          <NavigationRail
            testID="sidebar"
            role="navigation"
            accessibilityLabel={t("tab.label")}
            header={<SidebarHeader onCollapse={() => railExpanded.set(false)} />}
            footer={<SidebarDeviceFooter />}
          >
            <Each of={navItems()} key={(item) => item.id}>
              {(item) => (
                <NavigationRailItem
                  testID={`nav-${item().id}`}
                  label={item().label}
                  icon={item().icon}
                  selected={activeTab() === item().id}
                  onPress={() => selectTab(item().id)}
                />
              )}
            </Each>
          </NavigationRail>
        }
        topCapsule={
          <TopNavigationCapsule
            testID="top-nav-capsule"
            role="navigation"
            accessibilityLabel={t("tab.label")}
            leading={
              <Tooltip
                trigger={
                  <IconButton
                    testID="sidebar-expand"
                    icon="SidebarExpand"
                    size="sm"
                    iconSize={22}
                    accessibilityLabel={t("sidebar.expand")}
                    onPress={() => railExpanded.set(true)}
                  />
                }
              >
                {isDesktopAvailable ? `${t("sidebar.expand")} (${keymap.label("mod+\\")})` : t("sidebar.expand")}
              </Tooltip>
            }
          >
            <Each of={navItems()} key={(item) => item.id}>
              {(item) => (
                <NavigationRailItem
                  testID={`capsule-nav-${item().id}`}
                  label={item().label}
                  icon={item().icon}
                  selected={activeTab() === item().id}
                  onPress={() => selectTab(item().id)}
                />
              )}
            </Each>
          </TopNavigationCapsule>
        }
        floatingBottomBar={floating()}
        showBottomBar={!isRegular() && atRoot()}
        bottomBar={
          <TabBar
            testID="tab-bar"
            variant={floating() ? "floating" : "docked"}
            accessibilityLabel={t("tab.label")}
            items={navItems()}
            selected={activeTab()}
            onSelect={selectTab}
          />
        }
      >
        <TabStacks onBodyWidth={recordBodyWidth} />
        <ConfirmHost />
        {props.overlay?.()}
      </Scaffold>
    </ShellLayoutContext.Provider>
  );
}

function heldOrientation(): Orientation[] | undefined {
  const { width, height } = windowSize();
  if (Math.min(width, height) >= 600) return undefined;
  return width > height ? ["landscape"] : ["portrait"];
}
