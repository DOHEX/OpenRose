import { Text, View } from "nsh";
import { t } from "nsh/i18n";
import { Icon } from "nsh-icon";
import { Headphones, TriangleAlert } from "nsh-icon-lucide";
import {
  Alert,
  AlertDescription,
  AlertTitle,
  Button,
  Card,
  CardContent,
  Item,
  ItemActions,
  ItemContent,
  ItemDescription,
  ItemMedia,
  ItemTitle,
} from "shadcn-nsh";
import { BatteryCard } from "../components/BatteryCard";
import { GameModeSetting } from "../components/ConnectionControl";
import { EqControl } from "../components/EqControl";
import { FindSection, SpatialSection } from "../components/MoreSections";
import { NoiseControl } from "../components/NoiseControl";
import { handoffHeadphoneName } from "../rose/handoff";
import { offers } from "../rose/model";
import { remoteSource, SourceContext } from "../rose/source";
import { handoffClaim, handoffClaiming, remote, state } from "../rose/store";
import { cardRow, Page } from "../ui";

/**
 * The headphone another online device holds, for the settings that device's session takes (docs/adr/0010): battery and
 * firmware to read, noise control, effects and find device to change. What is not here is absent, not greyed out; the
 * claim button moves the headphone here for it.
 */
export function RemoteDevicePage() {
  const firmware = remoteSource.reported("firmware");
  const claim = (
    <Button
      variant="default"
      size="sm"
      pending={handoffClaiming()}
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
            <Alert icon={TriangleAlert} testID="remote-gone">
              <AlertTitle>{t("remote.goneTitle")}</AlertTitle>
              <AlertDescription>{t("remote.goneBody")}</AlertDescription>
            </Alert>
          }
        >
          <Card testID="remote-header" sharedBounds="handoff-remote">
            <CardContent>
              <Item size="sm" style={cardRow}>
                <ItemMedia class="size-6">
                  <View sharedElement="handoff-remote-icon">
                    <Icon icon={Headphones} size={20} class="text-primary" />
                  </View>
                </ItemMedia>
                <ItemContent>
                  <ItemTitle>{handoffHeadphoneName(state().handoff) ?? ""}</ItemTitle>
                  <ItemDescription testID="remote-holder">
                    {t("remote.via", { holder: remoteSource.holder() ?? "" })}
                  </ItemDescription>
                </ItemContent>
                <ItemActions>{claim}</ItemActions>
              </Item>
            </CardContent>
          </Card>
          <BatteryCard />
          <NoiseControl />
          <EqControl />
          <SpatialSection />
          <If when={offers(remoteSource.model(), "gameMode")}>
            <Card testID="remote-game">
              <CardContent>
                <GameModeSetting />
              </CardContent>
            </Card>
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
