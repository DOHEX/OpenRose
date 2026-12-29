import { signal, Text, View, windowSize } from "nsh";
import { isAvailable as isDesktopAvailable } from "nsh/desktop";
import { t } from "nsh/i18n";
import { CircleX } from "nsh-icon-lucide";
import { Button, DropdownMenu, DropdownMenuItem, IconButton, ProgressIndicator, Tooltip } from "nsh-miuix";
import { BackgroundGuide } from "../components/BackgroundGuide";
import { BatteryCard } from "../components/BatteryCard";
import { ConnectionControl } from "../components/ConnectionControl";
import { EqControl } from "../components/EqControl";
import { NoiseControl } from "../components/NoiseControl";
import { PhaseBadge } from "../components/PhaseBadge";
import { UpdateNotice } from "../components/UpdateNotice";
import { hasHyperosPage } from "../hyperos";
import { leaveDevice, pushDevice } from "../nav";
import { connect, disconnect, progress, refresh, reported, state } from "../rose/store";
import { Alert, Page } from "../ui";
import { DeviceMoreCard } from "./MoreSettings";

const rereading = signal(false);

async function reread() {
  if (rereading()) return;
  rereading.set(true);
  try {
    await refresh();
  } finally {
    rereading.set(false);
  }
}

/**
 * Trailing actions in the Device Home header: connection phase, switch-device button, on desktops a read-again button
 * (moving into the overflow menu on very narrow `<420pt` windows so the title stays readable; touch screens pull to
 * refresh instead), and the device menu where it has an entry. Uses Miuix symbols throughout with `44×44` auto-glass
 * `md` buttons inside mobile `TopAppBar`.
 */
export function DeviceHeaderActions() {
  const iconSize = isDesktopAvailable ? "sm" : "md";
  const narrowDesktop = () => isDesktopAvailable && windowSize().width < 420;
  const showOverflow = () => hasHyperosPage() || narrowDesktop();
  return (
    <View class="flex-row items-center gap-1">
      <PhaseBadge />
      <Tooltip
        trigger={
          <IconButton
            icon="Bluetooth"
            size={iconSize}
            accessibilityLabel={t("menu.switchDevice")}
            testID="switch-device-button"
            onPress={() => pushDevice({ id: "devices" })}
          />
        }
      >
        {t("menu.switchDevice")}
      </Tooltip>
      <If when={isDesktopAvailable && !narrowDesktop()}>
        <Tooltip
          trigger={
            <IconButton
              icon={rereading() ? undefined : "Refresh"}
              size="sm"
              accessibilityLabel={t("menu.refresh")}
              testID="refresh-button"
              disabled={rereading()}
              onPress={() => void reread()}
            >
              <If when={rereading()}>
                <ProgressIndicator variant="infinite" />
              </If>
            </IconButton>
          }
        >
          {t("menu.refresh")}
        </Tooltip>
      </If>
      <If when={showOverflow()}>
        <DropdownMenu
          align="end"
          placement="bottom"
          anchorIcon="More"
          trigger={
            <IconButton
              icon="More"
              size={iconSize}
              accessibilityLabel={t("menu.device")}
              testID="device-menu-button"
            />
          }
        >
          <If when={narrowDesktop()}>
            <DropdownMenuItem
              testID="refresh-button"
              disabled={rereading()}
              onSelect={() => void reread()}
            >
              {t("menu.refresh")}
            </DropdownMenuItem>
          </If>
          <If when={hasHyperosPage()}>
            <DropdownMenuItem testID="menu-hyperos" onSelect={() => pushDevice({ id: "hyperos" })}>
              {t("menu.hyperos")}
            </DropdownMenuItem>
          </If>
        </DropdownMenu>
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
        <Alert
          variant="destructive"
          icon={CircleX}
          title={t(progress() === "failed" ? "home.failed" : "home.lost")}
          testID="link-lost"
        >
          <If when={state().error}>
            {(e) => <Text class="text-xs text-destructive">{e()}</Text>}
          </If>
          <View class="flex-row">
            <Button
              size="sm"
              variant="default"
              testID="reconnect"
              onPress={() => state().address && void connect(state().address!)}
            >
              {t("home.reconnect")}
            </Button>
          </View>
        </Alert>
      </If>
      <UpdateNotice />
      <BackgroundGuide />
      <BatteryCard />
      <NoiseControl />
      <EqControl />
      <ConnectionControl />
      <DeviceMoreCard />
      <Button
        variant="destructive"
        size="lg"
        class="w-full"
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
