import { signal, Text, View } from "nsh";
import { isAvailable as isDesktopAvailable } from "nsh/desktop";
import { t } from "nsh/i18n";
import { Icon } from "nsh-icon";
import { Bluetooth, CircleX, Ellipsis, RotateCw } from "nsh-icon-lucide";
import {
  Alert,
  AlertDescription,
  AlertTitle,
  Button,
  IconButton,
  Menu,
  MenuContent,
  MenuItem,
  MenuTrigger,
  Spinner,
} from "shadcn-nsh";
import { colors } from "shadcn-nsh/theme";
import { BackgroundGuide } from "../components/BackgroundGuide";
import { BatteryCard } from "../components/BatteryCard";
import { ConnectionControl } from "../components/ConnectionControl";
import { EqControl } from "../components/EqControl";
import { NoiseControl } from "../components/NoiseControl";
import { PhaseBadge } from "../components/PhaseBadge";
import { hasHyperosPage } from "../hyperos";
import { leaveDevice, pushDevice } from "../nav";
import { connect, disconnect, model, progress, refresh, reported, state } from "../rose/store";
import { Page } from "../ui";
import { DeviceMoreCard } from "./MoreSettings";

/** A read-back of every capability in flight, from the pull or the desktop button. */
const rereading = signal(false);

/** Asks the device to report every capability again, except those it never reports back. */
async function reread() {
  if (rereading()) return;
  rereading.set(true);
  try {
    await refresh((model()?.capabilities ?? []).filter((c) => c !== "findDevice" && c !== "timeSync"));
  } finally {
    rereading.set(false);
  }
}

/**
 * Trailing actions in the Device Home header: connection phase, switch-device button, on the desktops a read-again
 * button (touch screens pull the page instead), and the device menu where it has an entry (HyperOS integration).
 */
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
        <Icon icon={Bluetooth} size={20} class="text-foreground" />
      </IconButton>
      <If when={isDesktopAvailable}>
        <IconButton
          variant="ghost"
          accessibilityLabel={t("menu.refresh")}
          testID="refresh-button"
          disabled={rereading()}
          onPress={() => void reread()}
        >
          <If when={rereading()} else={<Icon icon={RotateCw} size={20} class="text-foreground" />}>
            <Spinner size="sm" tint={colors.foreground} />
          </If>
        </IconButton>
      </If>
      <If when={hasHyperosPage()}>
        <Menu>
          <MenuTrigger size="icon" variant="ghost" accessibilityLabel={t("menu.device")} testID="device-menu-button">
            <Icon icon={Ellipsis} size={20} class="text-foreground" />
          </MenuTrigger>
          <MenuContent align="end" testID="device-menu">
            <MenuItem testID="menu-hyperos" onSelect={() => pushDevice({ id: "hyperos" })}>
              {t("menu.hyperos")}
            </MenuItem>
          </MenuContent>
        </Menu>
      </If>
    </View>
  );
}

/**
 * The device home: battery, noise control, EQ, connection & audio, more settings links, from what the model offers,
 * and 断开连接 at the end. On touch screens pulling it down reads every capability again.
 */
export function DeviceHome() {
  const firmware = reported("firmware");
  return (
    <Page testID="home" refreshing={rereading()} onRefresh={isDesktopAvailable ? undefined : () => void reread()}>
      <If when={progress() === "lost" || progress() === "failed"}>
        <Alert variant="destructive" testID="link-lost">
          <Icon icon={CircleX} class="text-destructive" />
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
      <BackgroundGuide />
      <BatteryCard />
      <NoiseControl />
      <EqControl />
      <ConnectionControl />
      <DeviceMoreCard />
      <Button
        variant="destructive"
        testID="disconnect"
        onPress={() => {
          leaveDevice();
          void disconnect();
        }}
      >
        {t("menu.disconnect")}
      </Button>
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
