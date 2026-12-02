import { Text, View } from "nsh";
import { t } from "nsh/i18n";
import { Alert, AlertDescription, AlertTitle, Button, IconButton, Menu, MenuContent, MenuItem, MenuTrigger } from "shadcn-nsh";
import { BackgroundGuide } from "../components/BackgroundGuide";
import { BatteryCard } from "../components/BatteryCard";
import { ConnectionControl } from "../components/ConnectionControl";
import { EqControl } from "../components/EqControl";
import { NoiseControl } from "../components/NoiseControl";
import { PhaseBadge } from "../components/PhaseBadge";
import { leaveDevice, openDiagnostics, pushDevice } from "../nav";
import { connect, disconnect, model, progress, refresh, reported, state } from "../rose/store";
import { AppIcon, Page } from "../ui";
import { DeviceMoreCard } from "./MoreSettings";

/** Trailing actions in the Device Home header: connection phase, switch-device button, and device menu. */
export function DeviceHeaderActions() {
  return (
    <View class="flex-row items-center gap-1">
      <PhaseBadge />
      <IconButton
        variant="ghost"
        accessibilityLabel={t("menu.switchDevice")}
        testID="switch-device-button"
        onPress={() => pushDevice({ id: "devices" })}
      >
        <AppIcon name="bluetooth" size="md" />
      </IconButton>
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
              leaveDevice();
              void disconnect();
            }}
          >
            {t("menu.disconnect")}
          </MenuItem>
        </MenuContent>
      </Menu>
    </View>
  );
}

/** The device home: battery, noise control, EQ, connection & audio, more settings links, from what the model offers. */
export function DeviceHome() {
  const firmware = reported("firmware");
  const untested = () => {
    const m = model();
    return !!m && m.validation.length > 0 && m.validation.every((v) => v.level === "static");
  };
  return (
    <Page testID="home">
      <If when={progress() === "lost" || progress() === "failed"}>
        <Alert variant="destructive" testID="link-lost">
          <AppIcon name="circle-x" size="sm" tone="destructive" />
          <AlertTitle>{t(progress() === "failed" ? "home.failed" : "home.lost")}</AlertTitle>
          <AlertDescription>
            <If when={state().error}>
              {(e) => <Text class="text-xs text-destructive">{e()}</Text>}
            </If>
            <Button
              size="sm"
              variant="outline"
              testID="reconnect"
              onPress={() => state().address && void connect(state().address!)}
            >
              {t("home.reconnect")}
            </Button>
          </AlertDescription>
        </Alert>
      </If>
      <If when={untested()}>
        <Alert testID="untested">
          <AppIcon name="info" size="sm" tone="muted" />
          <AlertTitle>{t("home.untestedTitle")}</AlertTitle>
          <AlertDescription>
            <Text class="text-xs text-muted-foreground">{t("home.untestedBody")}</Text>
            <Button size="sm" variant="outline" onPress={() => openDiagnostics()}>
              {t("home.openDiagnostics")}
            </Button>
          </AlertDescription>
        </Alert>
      </If>
      <BackgroundGuide />
      <BatteryCard />
      <NoiseControl />
      <EqControl />
      <ConnectionControl />
      <DeviceMoreCard />
      <If when={firmware()}>
        {(f) => (
          <Text class="px-1 text-xs text-muted-foreground" testID="firmware">
            {t("home.firmware", { version: f().display })}
          </Text>
        )}
      </If>
    </Page>
  );
}
