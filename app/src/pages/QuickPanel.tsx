import { effect, host, signal, Text, View } from "nsh";
import { Sheet } from "nsh/base";
import { t } from "nsh/i18n";
import { Button, HorizontalDivider, ScrollArea } from "nsh-miuix";
import { blur } from "../state/appearance";
import { BatteryCard } from "../components/BatteryCard";
import { GameModeSetting } from "../components/ConnectionControl";
import { EqPresetSetting } from "../components/EqControl";
import { HandoffCard } from "../components/HandoffCard";
import { NoiseControl } from "../components/NoiseControl";
import { PhaseBadge } from "../components/PhaseBadge";
import { offers } from "../rose/model";
import { model, progress } from "../rose/store";
import { alpha, colors } from "../app/theme";
import { Empty, Section } from "../ui";

/**
 * The quick panel (Android, `host.params.panel`, docs/architecture.md 6.6): a Miuix-styled bottom sheet opened from
 * the connection notification. Where the activity blurs what is behind its window (`host.params.blur`, Android 12+),
 * the scrim is lighter and the panel lets the blur through.
 */
export function QuickPanel() {
  const open = signal(true);
  const blurred = () => host.params.blur === true && blur();
  effect(() => {
    if (host.params.blur === true && !blur()) host.post("panel.unblur");
  });
  return (
    <Sheet
      open={open()}
      side="bottom"
      closeOnSwipe
      detents={["medium", "large"]}
      grabber
      grabberClass="w-full items-center py-2"
      grabberContent={<View class="h-1 w-11 rounded-full bg-muted-foreground/25" />}
      popupStyle={{
        backgroundColor: blurred() ? alpha(colors.background, BLURRED_FILL) : colors.background,
        borderTopLeftRadius: 28,
        borderTopRightRadius: 28,
        overflow: "hidden",
      }}
      backdropStyle={{
        backgroundColor: blurred() ? alpha(colors.scrim, BLURRED_SCRIM) : colors.scrim,
      }}
      accessibilityLabel={t("panel.title")}
      testID="panel"
      onOpenChange={({ open: next }) => {
        open.set(next);
        if (!next && blurred()) host.post("panel.unblur");
      }}
      onClose={() => host.post("panel.close")}
    >
      <ScrollArea emitScroll={false}>
        <View class="w-full items-center pt-2" style={contentInsets}>
          <QuickPanelContent onOpenApp={() => host.post("panel.openApp")} />
        </View>
      </ScrollArea>
    </Sheet>
  );
}

/**
 * What the quick panel shows, on Android's sheet and in the desktop tray's popup (`TrayPanel`): the device name, the
 * phase badge and 全部设置 (`onOpenApp`), then the live controls, or handoff and an empty state while disconnected.
 */
export function QuickPanelContent(props: { onOpenApp: () => void }) {
  const live = () => progress() === "connecting" || progress() === "connected" || progress() === "loaded";
  const hasEq = () => offers(model(), "eqPreset") && (model()?.eqPresets.length ?? 0) > 0;
  const hasGame = () => offers(model(), "gameMode");
  return (
    <View sharedScope="quick-panel" class="w-full max-w-xl gap-3">
      <View class="flex-row items-center gap-2 px-1">
        <Text role="header" class="flex-1 text-base font-semibold text-foreground">
          {model()?.displayName ?? t("panel.title")}
        </Text>
        <If when={live()}>
          <PhaseBadge />
        </If>
        <Button
          size="sm"
          testID="panel-open-app"
          accessibilityLabel={t("panel.openApp")}
          onPress={props.onOpenApp}
        >
          {t("panel.allSettings")}
        </Button>
      </View>
      <If
        when={live()}
        else={
          <View class="gap-3">
            <HandoffCard />
            <Empty
              icon="BluetoothHeadphones"
              title={t("panel.notConnected")}
              description={t("panel.notConnectedHint")}
            />
          </View>
        }
      >
        <BatteryCard />
        <NoiseControl />
        <If when={hasEq() || hasGame()}>
          <Section title={t("panel.sound")} testID="panel-sound" padded>
            <View class="gap-3">
              <EqPresetSetting />
              <If when={hasEq() && hasGame()}>
                <HorizontalDivider inset={0} />
              </If>
              <GameModeSetting />
            </View>
          </Section>
        </If>
      </If>
    </View>
  );
}

const BLURRED_FILL = 0.78;
const BLURRED_SCRIM = 0.5;

const contentInsets = {
  paddingLeft: "calc(env(safe-area-inset-left) + 16px)",
  paddingRight: "calc(env(safe-area-inset-right) + 16px)",
  paddingBottom: "calc(env(safe-area-inset-bottom) + 16px)",
} as const;
