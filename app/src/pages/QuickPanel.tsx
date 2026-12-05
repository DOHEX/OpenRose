import { host, Scroll, signal, Text, View } from "nsh";
import { t } from "nsh/i18n";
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
import { BatteryCard } from "../components/BatteryCard";
import { GameModeSetting } from "../components/ConnectionControl";
import { HandoffCard } from "../components/HandoffCard";
import { EqPresetSetting } from "../components/EqControl";
import { NoiseControl } from "../components/NoiseControl";
import { PhaseBadge } from "../components/PhaseBadge";
import { offers } from "../rose/model";
import { model, progress } from "../rose/store";
import { AppIcon } from "../ui";

/**
 * The quick panel (Android, `host.params.panel`, docs/architecture.md 6.6): a sheet over whatever is in front, opened
 * from the connection notification. It drives the same session as the app: battery, noise control, the EQ preset and
 * game mode, and a way into the full settings. Closing it ends the activity once the sheet is gone.
 */
export function QuickPanel() {
  const open = signal(true);
  const live = () => progress() === "connecting" || progress() === "connected" || progress() === "loaded";
  const hasEq = () => offers(model(), "eqPreset") && (model()?.eqPresets.length ?? 0) > 0;
  const hasGame = () => offers(model(), "gameMode");
  return (
    <Sheet open={open()} onOpenChange={({ open: next }) => open.set(next)} onClose={() => host.post("panel.close")}>
      <SheetContent
        side="bottom"
        detents={["medium", "large"]}
        scroll={false}
        accessibilityLabel={t("panel.title")}
        testID="panel"
        footer={
          <Button
            variant="secondary"
            class="w-full max-w-xl"
            testID="panel-open-app"
            onPress={() => host.post("panel.openApp")}
          >
            {t("panel.openApp")}
          </Button>
        }
        footerStyle={footerInsets}
      >
        <Scroll class="flex-1" contentClass="items-center pt-2 pb-4" contentStyle={contentInsets}>
          <View class="w-full max-w-xl gap-5">
            <View class="flex-row items-center gap-2 px-1">
              <Text role="header" class="flex-1 text-base font-semibold text-foreground">
                {model()?.displayName ?? t("panel.title")}
              </Text>
              <If when={live()}>
                <PhaseBadge />
              </If>
            </View>
            <If
              when={live()}
              else={
                <View class="gap-4">
                  <HandoffCard />
                  <Empty>
                    <EmptyHeader>
                      <EmptyMedia variant="icon">
                        <AppIcon name="headphones" size="lg" tone="muted" />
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
        </Scroll>
      </SheetContent>
    </Sheet>
  );
}

/** `px-4`, plus the side insets. */
const contentInsets = {
  paddingLeft: "calc(env(safe-area-inset-left) + 16px)",
  paddingRight: "calc(env(safe-area-inset-right) + 16px)",
} as const;

/** `px-4 pb-3`, plus the safe area. */
const footerInsets = {
  paddingLeft: "calc(env(safe-area-inset-left) + 16px)",
  paddingRight: "calc(env(safe-area-inset-right) + 16px)",
  paddingBottom: "calc(env(safe-area-inset-bottom) + 12px)",
  alignItems: "center",
} as const;
