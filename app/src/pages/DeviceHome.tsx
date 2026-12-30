import { signal, Text, View } from "nsh";
import { isAvailable as isDesktopAvailable } from "nsh/desktop";
import { t } from "nsh/i18n";
import { ArrowPreference, Button, Icon, IconButton, ProgressIndicator, Tooltip } from "nsh-miuix";
import { Presence } from "nsh-presence";
import { BackgroundGuide } from "../components/BackgroundGuide";
import { BatteryCard } from "../components/BatteryCard";
import { ConnectionControl } from "../components/ConnectionControl";
import { EqControl } from "../components/EqControl";
import { NoiseControl } from "../components/NoiseControl";
import { UpdateNotice } from "../components/UpdateNotice";
import { hasHyperosPage } from "../state/hyperos";
import { leaveDevice, pushDevice } from "../app/nav";
import { connect, disconnect, progress, refresh, reported, state } from "../rose/store";
import { Alert, motion, Page, Section } from "../ui";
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
 * Trailing actions in the Device Home header: switch-device button, plus on desktops a read-again button (touch
 * screens pull to refresh instead). Uses Miuix symbols throughout with `44×44` auto-glass `md` buttons inside mobile
 * `TopAppBar`.
 */
export function DeviceHeaderActions() {
  const iconSize = isDesktopAvailable ? "sm" : "md";
  return (
    <View class="flex-row items-center gap-1">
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
      <If when={isDesktopAvailable}>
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
    </View>
  );
}

/**
 * The device home: transient handshake/loading status, battery, noise control, EQ, connection & audio, more settings
 * links, standalone HyperOS integration entry when applicable, and 断开连接 at the end. On touch screens pulling it
 * down reads every capability again.
 */
export function DeviceHome() {
  const firmware = reported("firmware");
  const loadingPhase = () => progress() === "connecting" || progress() === "connected";
  let lastPhase: "connecting" | "connected" = "connecting";
  const phaseLabel = () => {
    const p = progress();
    if (p === "connecting" || p === "connected") lastPhase = p;
    return t(`phase.${lastPhase}`);
  };
  return (
    <Page testID="home" refreshing={rereading()} onRefresh={isDesktopAvailable ? undefined : () => void reread()}>
      <Presence
        show={loadingPhase()}
        appear
        style={motion.presence.rise.style}
        startingStyle={motion.presence.rise.startingStyle}
        endingStyle={motion.presence.rise.endingStyle}
      >
        <View testID="home-phase" class="flex-row items-center gap-2 px-1 py-0.5">
          <ProgressIndicator variant="infinite" />
          <Text class="text-xs text-muted-foreground">{phaseLabel()}</Text>
        </View>
      </Presence>
      <If when={progress() === "lost" || progress() === "failed"}>
        <Alert
          variant="destructive"
          icon="CloseSetCircleBottom"
          title={t(progress() === "failed" ? "home.failed" : "home.lost")}
          testID="link-lost"
        >
          <If when={state().error}>
            {(e) => <Text class="text-xs text-destructive">{e()}</Text>}
          </If>
          <View class="flex-row">
            <Button
              size="sm"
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
      <If when={hasHyperosPage()}>
        <Section testID="hyperos-card">
          <ArrowPreference
            testID="device-hyperos"
            title={t("hyperos.title")}
            startAction={
              <View class="size-6 items-center justify-center">
                <Icon name="ControlCenter" pixelSize={20} class="text-muted-foreground" />
              </View>
            }
            onPress={() => pushDevice({ id: "hyperos" })}
          />
        </Section>
      </If>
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
