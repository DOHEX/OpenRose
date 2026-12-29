import { View } from "nsh";
import { t } from "nsh/i18n";
import { Bluetooth, Gamepad2, Info, Link } from "nsh-icon-lucide";
import { HorizontalDivider, Switch } from "nsh-miuix";
import { named } from "../i18n";
import { audioMultipointCoupled, offers } from "../rose/model";
import { useSource } from "../rose/source";
import { model, reported, write } from "../rose/store";
import { Alert, Section } from "../ui";
import { Choice } from "./Choice";
import { Setting, canWrite } from "./Setting";

/** Game mode, when the model offers it: on the home and in the quick panel. */
export function GameModeSetting() {
  const src = useSource();
  const game = src.reported("gameMode");
  return (
    <If when={offers(src.model(), "gameMode")}>
      <Setting
        cap="gameMode"
        icon={Gamepad2}
        title={t("connection.game")}
        description={t("connection.gameHint")}
        unreported={game() == null}
        trailing={
          <Switch
            checked={game() === true}
            accessibilityLabel={t("connection.game")}
            disabled={!src.canWrite()}
            testID="game-mode"
            onChange={({ checked }) => void src.write({ kind: "setGameMode", enabled: checked })}
          />
        }
      />
    </If>
  );
}

/** Game mode, the audio mode and multipoint; where the model shares one state between the last two, the UI says so. */
export function ConnectionControl() {
  const mode = reported("audioMode");
  const multi = reported("multipoint");
  const m = () => model();
  const hasGame = () => offers(m(), "gameMode");
  const hasAudio = () => offers(m(), "audioMode") && m()!.audioModes.length > 0;
  const hasMulti = () => offers(m(), "multipoint");
  const any = () => hasGame() || hasAudio() || hasMulti();
  const coupled = () => audioMultipointCoupled(m());
  return (
    <If when={any()}>
      <Section title={t("connection.title")} testID="connection" padded>
        <View class="gap-3">
          <GameModeSetting />
          <If when={hasAudio()}>
            <>
              <If when={hasGame()}>
                <HorizontalDivider inset={0} />
              </If>
              <Setting cap="audioMode" icon={Bluetooth} title={t("connection.audio")} unreported={mode() == null}>
                <Choice
                  options={(m()?.audioModes ?? []).map((o) => ({ value: o.value, label: named("audio", o.name) }))}
                  value={mode() ?? null}
                  accessibilityLabel={t("connection.audio")}
                  placeholder={t("choice.placeholder")}
                  disabled={!canWrite()}
                  testID="audio-mode"
                  onChange={(value) => void write({ kind: "setAudioMode", value })}
                />
              </Setting>
            </>
          </If>
          <If when={hasMulti()}>
            <>
              <If when={hasGame() || hasAudio()}>
                <HorizontalDivider inset={0} />
              </If>
              <Setting
                cap="multipoint"
                icon={Link}
                title={t("connection.multipoint")}
                description={t("connection.multipointHint")}
                unreported={multi() == null}
                trailing={
                  <Switch
                    checked={multi() === true}
                    accessibilityLabel={t("connection.multipoint")}
                    disabled={!canWrite()}
                    testID="multipoint"
                    onChange={({ checked }) => void write({ kind: "setMultipoint", enabled: checked })}
                  />
                }
              />
            </>
          </If>
        </View>
      </Section>
      <If when={coupled()}>
        <Alert
          icon={Info}
          title={t("connection.coupledTitle")}
          description={t("connection.coupledBody")}
          testID="coupling"
        />
      </If>
    </If>
  );
}
