import { Text } from "nsh";
import { t } from "nsh/i18n";
import { Alert, AlertDescription, AlertTitle, Button } from "shadcn-nsh";
import { BackgroundGuide } from "../components/BackgroundGuide";
import { BatteryCard } from "../components/BatteryCard";
import { ConnectionControl } from "../components/ConnectionControl";
import { EqControl } from "../components/EqControl";
import { NoiseControl } from "../components/NoiseControl";
import { NotifyControl } from "../components/NotifyControl";
import { go } from "../nav";
import { connect, model, progress, reported, state } from "../rose/store";
import { AppIcon, Page } from "../ui";

/** The device home: battery, noise control, EQ, game mode, audio and multipoint, from what the model offers. */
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
            <Button size="sm" variant="outline" onPress={() => go("diagnostics")}>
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
      <NotifyControl />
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
