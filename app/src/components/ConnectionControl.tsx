import { t } from "nsh/i18n";
import { HorizontalDivider } from "nsh-miuix";
import { named } from "../app/i18n";
import { audioMultipointCoupled, offers } from "../rose/model";
import { useSource } from "../rose/source";
import { model, reported, write } from "../rose/store";
import { Alert, Section } from "../ui";
import { canWrite, SettingChoice, SettingSwitch } from "./Setting";

/** Game mode, when the model offers it: on the home and in the quick panel. */
export function GameModeSetting() {
  const src = useSource();
  const game = src.reported("gameMode");
  return (
    <If when={offers(src.model(), "gameMode")}>
      <SettingSwitch
        cap="gameMode"
        icon="GameConsole"
        title={t("connection.game")}
        description={t("connection.gameHint")}
        checked={game() === true}
        unreported={game() == null}
        disabled={!src.canWrite()}
        testID="game-mode"
        onChange={(enabled) => void src.write({ kind: "setGameMode", enabled })}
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
      <Section title={t("connection.title")} testID="connection">
        <GameModeSetting />
        <If when={hasAudio()}>
          <>
            <If when={hasGame()}>
              <HorizontalDivider />
            </If>
            <SettingChoice
              cap="audioMode"
              icon="Bluetooth"
              title={t("connection.audio")}
              options={(m()?.audioModes ?? []).map((o) => ({ value: o.value, label: named("audio", o.name) }))}
              value={mode() ?? null}
              placeholder={t("choice.placeholder")}
              unreported={mode() == null}
              disabled={!canWrite()}
              testID="audio-mode"
              onChange={(value) => void write({ kind: "setAudioMode", value })}
            />
          </>
        </If>
        <If when={hasMulti()}>
          <>
            <If when={hasGame() || hasAudio()}>
              <HorizontalDivider />
            </If>
            <SettingSwitch
              cap="multipoint"
              icon="Link"
              title={t("connection.multipoint")}
              description={t("connection.multipointHint")}
              checked={multi() === true}
              unreported={multi() == null}
              disabled={!canWrite()}
              testID="multipoint"
              onChange={(enabled) => void write({ kind: "setMultipoint", enabled })}
            />
          </>
        </If>
      </Section>
      <If when={coupled()}>
        <Alert
          icon="Info"
          title={t("connection.coupledTitle")}
          description={t("connection.coupledBody")}
          testID="coupling"
        />
      </If>
    </If>
  );
}
