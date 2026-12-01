import { View, type JSX } from "nsh";
import { t } from "nsh/i18n";
import { IconButton, Menu, MenuContent, MenuItem, MenuTrigger, Tabs, TabsList, TabsTrigger } from "shadcn-nsh";
import { colors } from "shadcn-nsh/theme";
import { go, route, type Route } from "../nav";
import { disconnect, model, refresh } from "../rose/store";
import { AppBar, AppIcon } from "../ui";
import { PhaseBadge } from "./PhaseBadge";

const sections = (): { value: Route; label: string }[] => [
  { value: "home", label: t("section.home") },
  { value: "more", label: t("section.more") },
  { value: "diagnostics", label: t("section.diagnostics") },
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
            <Menu>
              <MenuTrigger>
                <IconButton variant="ghost" accessibilityLabel={t("menu.device")} testID="device-menu-button">
                  <AppIcon name="ellipsis" size="md" />
                </IconButton>
              </MenuTrigger>
              <MenuContent align="end" testID="device-menu">
                <MenuItem
                  testID="menu-refresh"
                  onSelect={() =>
                    void refresh((model()?.capabilities ?? []).filter((c) => c !== "findDevice" && c !== "timeSync"))
                  }
                >
                  {t("menu.refresh")}
                </MenuItem>
                <MenuItem
                  testID="menu-disconnect"
                  variant="destructive"
                  onSelect={() => {
                    go("devices");
                    void disconnect();
                  }}
                >
                  {t("menu.disconnect")}
                </MenuItem>
              </MenuContent>
            </Menu>
          </View>
        }
      />
      <View
        class="items-center px-4 py-2"
        style={{
          borderBottomWidth: 0.5,
          borderBottomColor: colors.line,
        }}
      >
        <View class="w-full max-w-xl">
          <Tabs value={route()} onValueChange={(v) => go(v as Route)}>
            <TabsList fill testID="sections" accessibilityLabel={t("section.label")}>
              <Each of={sections()} key={(s) => s.value}>
                {(s) => (
                  <TabsTrigger value={s().value} class="flex-1">
                    {s().label}
                  </TabsTrigger>
                )}
              </Each>
            </TabsList>
          </Tabs>
        </View>
      </View>
      {props.children}
    </View>
  );
}
