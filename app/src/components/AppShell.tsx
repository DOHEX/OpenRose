import { horizontalSizeClass, platform, Text, View } from "nsh";
import { isAvailable as isDesktopAvailable, titleBar } from "nsh/desktop";
import { t } from "nsh/i18n";
import { isAvailable as isMobileAvailable, TabBar, type TabBarItem } from "nsh/mobile";
import { NavStack, Pressable, Separator } from "shadcn-nsh";
import { colors, surface } from "shadcn-nsh/theme";
import {
  activeStackDepth,
  activeTab,
  deviceStack,
  diagnosticsStack,
  selectTab,
  settingsStack,
  showingDevice,
  tabs,
  type Tab,
} from "../nav";
import { AppSettings } from "../pages/AppSettings";
import { DeviceHeaderActions, DeviceHome } from "../pages/DeviceHome";
import { DeviceListView } from "../pages/DeviceList";
import { Diagnostics } from "../pages/Diagnostics";
import { FindSettingsPage, SoundSettingsPage, TouchSettingsPage, WearSettingsPage } from "../pages/MoreSettings";
import { model } from "../rose/store";
import { AppIcon, Screen, type IconName } from "../ui";
import { PhaseBadge } from "./PhaseBadge";

interface NavItem {
  id: Tab;
  label: string;
  icon: IconName;
  mobileIcon: string | undefined;
}

function navItems(): NavItem[] {
  return [
    {
      id: "device",
      label: t("tab.device"),
      icon: "headphones",
      mobileIcon: platform.select({ ios: "headphones", android: "rose_tab_headphones" }),
    },
    {
      id: "diagnostics",
      label: t("tab.diagnostics"),
      icon: "activity",
      mobileIcon: platform.select({ ios: "waveform.path.ecg", android: "rose_tab_diagnostics" }),
    },
    {
      id: "settings",
      label: t("tab.settings"),
      icon: "sliders",
      mobileIcon: platform.select({ ios: "slider.horizontal.3", android: "rose_tab_settings" }),
    },
  ];
}

function Sidebar() {
  const items = () => navItems();
  const chromeBg = () => surface("chrome").style.backgroundColor ?? colors.background;
  return (
    <View
      testID="sidebar"
      class="w-56 shrink-0"
      style={{
        backgroundColor: chromeBg(),
        borderEndWidth: 0.5,
        borderEndColor: colors.line,
      }}
    >
      <View
        desktop={{ windowDrag: true }}
        style={{
          backgroundColor: chromeBg(),
          borderBottomWidth: 0.5,
          borderBottomColor: colors.line,
        }}
      >
        <View
          class="flex-row items-center gap-2"
          style={{
            height: Math.max(44, isDesktopAvailable ? titleBar().height : 44),
            paddingLeft: (isDesktopAvailable ? titleBar().left : 0) + 12,
            paddingRight: 12,
          }}
        >
          <AppIcon name="headphones" size="md" tone="primary" />
          <Text class="text-sm font-semibold text-foreground">{t("app.name")}</Text>
        </View>
      </View>
      <View role="tablist" accessibilityLabel={t("tab.label")} class="flex-1 gap-1 px-2 py-2">
        <Each of={items()} key={(item) => item.id}>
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
                    <AppIcon name={item().icon} size="sm" tone={selected() ? "primary" : "muted"} />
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
    </View>
  );
}

function CompactTabBar() {
  const items = () => navItems();
  const chromeBg = () => surface("chrome").style.backgroundColor ?? colors.background;
  return (
    <If when={activeStackDepth() <= 1}>
      <View
        testID="tab-bar"
        role="tablist"
        accessibilityLabel={t("tab.label")}
        class="flex-row items-stretch"
        style={{
          backgroundColor: chromeBg(),
          borderTopWidth: 0.5,
          borderTopColor: colors.line,
          paddingBottom: "env(safe-area-inset-bottom)",
        }}
      >
        <Each of={items()} key={(item) => item.id}>
          {(item) => {
            const selected = () => activeTab() === item().id;
            return (
              <Pressable
                testID={`tab-${item().id}`}
                role="tab"
                selected={selected()}
                class="min-h-12 flex-1 items-center justify-center gap-0.5 py-1.5"
                onPress={() => selectTab(item().id)}
              >
                <AppIcon name={item().icon} size="sm" tone={selected() ? "primary" : "muted"} />
                <Text class={`text-xs ${selected() ? "font-medium text-primary" : "text-muted-foreground"}`}>
                  {item().label}
                </Text>
              </Pressable>
            );
          }}
        </Each>
      </View>
    </If>
  );
}

function BottomBar() {
  if (isMobileAvailable) {
    const mobileItems = (): TabBarItem[] =>
      navItems().map((item) => ({
        title: item.label,
        icon: item.mobileIcon,
      }));
    return (
      <TabBar
        testID="tab-bar"
        items={mobileItems()}
        selectedIndex={tabs.indexOf(activeTab())}
        hidden={activeStackDepth() > 1}
        onChange={({ index }) => {
          const next = tabs[index];
          if (next) selectTab(next);
        }}
      />
    );
  }
  return <CompactTabBar />;
}

function DeviceStack() {
  const isActive = () => activeTab() === "device";
  return (
    <NavStack state={deviceStack} testID="stack-device">
      {(route) => {
        switch (route.id) {
          case "root":
            return (
              <Screen
                active={isActive()}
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
              <Screen active={isActive()} title={t("list.switchTitle")}>
                <DeviceListView />
              </Screen>
            );
          case "touch":
            return (
              <Screen active={isActive()} title={t("more.touch")}>
                <TouchSettingsPage />
              </Screen>
            );
          case "sound":
            return (
              <Screen active={isActive()} title={t("more.sound")}>
                <SoundSettingsPage />
              </Screen>
            );
          case "wear":
            return (
              <Screen active={isActive()} title={t("more.wear")}>
                <WearSettingsPage />
              </Screen>
            );
          case "find":
            return (
              <Screen active={isActive()} title={t("more.find")}>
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
        <Screen active={activeTab() === "diagnostics"} title={t("tab.diagnostics")}>
          <Diagnostics />
        </Screen>
      )}
    </NavStack>
  );
}

function SettingsStack() {
  return (
    <NavStack state={settingsStack} testID="stack-settings">
      {() => (
        <Screen active={activeTab() === "settings"} title={t("settings.title")}>
          <AppSettings />
        </Screen>
      )}
    </NavStack>
  );
}

/** Adaptive application shell: persistent sidebar at regular widths (≥600pt), bottom tab bar on compact widths. */
export function AppShell() {
  const regular = () => horizontalSizeClass() === "regular";
  return (
    <View class="flex-1 bg-background" style={{ flexDirection: regular() ? "row" : "column" }}>
      <If when={regular()}>
        <Sidebar />
      </If>
      <View class="min-h-0 min-w-0 flex-1">
        <View class="flex-1" style={{ display: activeTab() === "device" ? "flex" : "none" }}>
          <DeviceStack />
        </View>
        <View class="flex-1" style={{ display: activeTab() === "diagnostics" ? "flex" : "none" }}>
          <DiagnosticsStack />
        </View>
        <View class="flex-1" style={{ display: activeTab() === "settings" ? "flex" : "none" }}>
          <SettingsStack />
        </View>
      </View>
      <If when={!regular()}>
        <BottomBar />
      </If>
    </View>
  );
}
