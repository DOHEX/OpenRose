import { Text, View } from "nsh";
import { t } from "nsh/i18n";
import { Icon } from "nsh-icon";
import { Headphones, TriangleAlert } from "nsh-icon-lucide";
import { BasicComponent, Button } from "nsh-miuix";
import { BatteryCard } from "../components/BatteryCard";
import { GameModeSetting } from "../components/ConnectionControl";
import { EqControl } from "../components/EqControl";
import { FindSection, SpatialSection } from "../components/MoreSections";
import { NoiseControl } from "../components/NoiseControl";
import { handoffHeadphoneName } from "../rose/handoff";
import { offers } from "../rose/model";
import { remoteSource, SourceContext } from "../rose/source";
import { handoffClaim, handoffClaiming, remote, state } from "../rose/store";
import { Alert, Page, Section } from "../ui";

/**
 * The headphone another online device holds, for the settings that device's session takes (docs/adr/0010): battery and
 * firmware to read, noise control, effects and find device to change. What is not here is absent, not greyed out; the
 * claim button moves the headphone here for it.
 */
export function RemoteDevicePage() {
  const firmware = remoteSource.reported("firmware");
  const claim = (
    <Button
      variant="primary"
      size="sm"
      loading={handoffClaiming()}
      testID="remote-claim"
      onPress={() => void handoffClaim()}
    >
      {t("handoff.claim")}
    </Button>
  );
  return (
    <SourceContext.Provider value={remoteSource}>
      <Page testID="remote">
        <If
          when={remote()}
          else={
            <Alert
              icon={TriangleAlert}
              title={t("remote.goneTitle")}
              description={t("remote.goneBody")}
              testID="remote-gone"
            />
          }
        >
          <Section testID="remote-header" sharedBounds="handoff-remote" padded={false}>
            <BasicComponent
              interactive={false}
              title={handoffHeadphoneName(state().handoff) ?? ""}
              summary={t("remote.via", { holder: remoteSource.holder() ?? "" })}
              startAction={
                <View sharedElement="handoff-remote-icon" class="size-6 items-center justify-center">
                  <Icon icon={Headphones} size={20} class="text-primary" />
                </View>
              }
              endAction={claim}
            />
          </Section>
          <BatteryCard />
          <NoiseControl />
          <EqControl />
          <SpatialSection />
          <If when={offers(remoteSource.model(), "gameMode")}>
            <Section testID="remote-game">
              <GameModeSetting />
            </Section>
          </If>
          <FindSection />
          <If when={firmware()}>
            {(f) => (
              <Text class="px-1 text-xs text-muted-foreground" testID="firmware">
                {t("home.firmware", { version: f().display })}
              </Text>
            )}
          </If>
        </If>
      </Page>
    </SourceContext.Provider>
  );
}
