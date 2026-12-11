import { host, Scroll, signal, Text, View } from "nsh";
import { t } from "nsh/i18n";
import { Icon } from "nsh-icon";
import { Headphones } from "nsh-icon-lucide";
import {
  Button,
  Card,
  CardContent,
  CardHeader,
  CardTitle,
  Empty,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
  Separator,
  Sheet,
  SheetContent,
} from "shadcn-nsh";
import { alpha, colors } from "shadcn-nsh/theme";
import { BatteryCard } from "../components/BatteryCard";
import { GameModeSetting } from "../components/ConnectionControl";
import { HandoffCard } from "../components/HandoffCard";
import { EqPresetSetting } from "../components/EqControl";
import { NoiseControl } from "../components/NoiseControl";
import { PhaseBadge } from "../components/PhaseBadge";
import { offers } from "../rose/model";
import { model, progress } from "../rose/store";

/**
 * The quick panel (Android, `host.params.panel`, docs/architecture.md 6.6): a sheet over whatever is in front, opened
 * from the connection notification. It drives the same session as the app: battery, noise control, the EQ preset and
 * game mode, and a way into the full settings. Closing it ends the activity once the sheet is gone.
 *
 * Where the activity blurs what is behind its window (`host.params.blur`, Android 12+), the scrim is lighter and the panel
 * lets the blur through; the blur starts to clear as soon as the sheet starts to close (`panel.unblur`).
 */
export function QuickPanel() {
  const open = signal(true);
  const blurred = host.params.blur === true;
  return (
    <Sheet open={open()} onOpenChange={(next) => {
        open.set(next);
        if (!next && blurred) host.post("panel.unblur");
      }} onClose={() => host.post("panel.close")}>
      <SheetContent
        side="bottom"
        detents={["medium", "large"]}
        scroll={false}
        popupStyle={[edgeToEdge, blurred ? { backgroundColor: alpha(colors.card, BLURRED_FILL) } : null]}
        backdropStyle={blurred ? { backgroundColor: alpha(colors.scrim, BLURRED_SCRIM) } : undefined}
        accessibilityLabel={t("panel.title")}
        testID="panel"
      >
        <Scroll class="flex-1" contentClass="items-center pt-2" contentStyle={contentInsets}>
          <QuickPanelContent onOpenApp={() => host.post("panel.openApp")} />
        </Scroll>
      </SheetContent>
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
    <View class="w-full max-w-xl gap-5">
      <View class="flex-row items-center gap-2 px-1">
        <Text role="header" class="flex-1 text-base font-semibold text-foreground">
          {model()?.displayName ?? t("panel.title")}
        </Text>
        <If when={live()}>
          <PhaseBadge />
        </If>
        <Button
          size="sm"
          variant="secondary"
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
          <View class="gap-4">
            <HandoffCard />
            <Empty>
              <EmptyHeader>
                <EmptyMedia variant="icon">
                  <Icon icon={Headphones} size={24} class="text-muted-foreground" />
                </EmptyMedia>
                <EmptyTitle>{t("panel.notConnected")}</EmptyTitle>
                <EmptyDescription>{t("panel.notConnectedHint")}</EmptyDescription>
              </EmptyHeader>
            </Empty>
          </View>
        }
      >
        <BatteryCard />
        <NoiseControl />
        <If when={hasEq() || hasGame()}>
          <Card testID="panel-sound">
            <CardHeader>
              <CardTitle>{t("panel.sound")}</CardTitle>
            </CardHeader>
            <CardContent>
              <EqPresetSetting />
              <If when={hasEq() && hasGame()}>
                <Separator />
              </If>
              <GameModeSetting />
            </CardContent>
          </Card>
        </If>
      </If>
    </View>
  );
}

/** The panel's fill over the window blur: the theme's glass floor, as the blurred tab bar's (`TabBar`). */
const BLURRED_FILL = 0.72;

/** How much of the theme's scrim stays over the window blur: the blur already sets the panel apart. */
const BLURRED_SCRIM = 0.5;

/**
 * The panel runs to the screen's bottom edge: the body scrolls under the gesture bar, and the room above the home
 * indicator is the body's own last padding (`contentInsets`) rather than a strip of the panel under it.
 */
const edgeToEdge = { paddingBottom: 0 } as const;

/** `px-4 pb-4`, plus the side and bottom insets. */
const contentInsets = {
  paddingLeft: "calc(env(safe-area-inset-left) + 16px)",
  paddingRight: "calc(env(safe-area-inset-right) + 16px)",
  paddingBottom: "calc(env(safe-area-inset-bottom) + 16px)",
} as const;
