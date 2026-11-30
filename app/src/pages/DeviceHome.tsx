import { Text } from "nsh";
import { t } from "nsh/i18n";
import { BatteryCard } from "../components/BatteryCard";
import { ConnectionControl } from "../components/ConnectionControl";
import { EqControl } from "../components/EqControl";
import { NoiseControl } from "../components/NoiseControl";
import { go } from "../nav";
import { connect, model, progress, reported, state } from "../rose/store";
import { Button, Notice, Page } from "../ui";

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
        <Notice
          variant="destructive"
          testID="link-lost"
          title={t(progress() === "failed" ? "home.failed" : "home.lost")}
          description={state().error ?? undefined}
          action={
            <Button size="sm" variant="outline" testID="reconnect" onPress={() => state().address && void connect(state().address!)}>
              {t("home.reconnect")}
            </Button>
          }
        />
      </If>
      <If when={untested()}>
        <Notice
          variant="info"
          testID="untested"
          title={t("home.untestedTitle")}
          description={t("home.untestedBody")}
          action={
            <Button size="sm" variant="outline" onPress={() => go("diagnostics")}>
              {t("home.openDiagnostics")}
            </Button>
          }
        />
      </If>
      <BatteryCard />
      <NoiseControl />
      <EqControl />
      <ConnectionControl />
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
