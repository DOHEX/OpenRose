import { View, type JSX } from "nsh";
import { t } from "nsh/i18n";
import { go, route, type Route } from "../nav";
import { disconnect, model, refresh } from "../rose/store";
import { AppBar, IconButton, Menu, MenuItem, Segmented } from "../ui";
import { PhaseBadge } from "./PhaseBadge";

const sections = (): { value: Route; label: string; icon: "headphones" | "sliders" | "activity" }[] => [
  { value: "home", label: t("section.home"), icon: "headphones" },
  { value: "more", label: t("section.more"), icon: "sliders" },
  { value: "diagnostics", label: t("section.diagnostics"), icon: "activity" },
];

/** The frame of the device screens: the app bar with the phase, a device menu, and the three sections. */
export function DeviceShell(props: { children?: JSX.Element }) {
  return (
    <View class="flex-1">
      <AppBar
        title={model()?.displayName ?? t("app.name")}
        onBack={() => go("devices")}
        backLabel={t("back")}
        trailing={
          <View class="flex-row items-center gap-2">
            <PhaseBadge />
            <Menu
              testID="device-menu"
              trigger={<IconButton icon="ellipsis" accessibilityLabel={t("menu.device")} testID="device-menu-button" />}
            >
              <MenuItem
                icon="refresh"
                label={t("menu.refresh")}
                testID="menu-refresh"
                onSelect={() =>
                  void refresh((model()?.capabilities ?? []).filter((c) => c !== "findDevice" && c !== "timeSync"))
                }
              />
              <MenuItem
                icon="unplug"
                label={t("menu.disconnect")}
                testID="menu-disconnect"
                onSelect={() => {
                  go("devices");
                  void disconnect();
                }}
              />
            </Menu>
          </View>
        }
      />
      <View class="items-center border-b border-border px-4 py-2">
        <View class="w-full max-w-xl">
          <Segmented
            items={sections()}
            value={route()}
            accessibilityLabel={t("section.label")}
            testID="sections"
            onChange={go}
          />
        </View>
      </View>
      {props.children}
    </View>
  );
}

