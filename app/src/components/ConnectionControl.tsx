import { t } from "nsh/i18n";
import { named } from "../i18n";
import { audioMultipointCoupled, offers } from "../rose/model";
import { model, reported, write } from "../rose/store";
import { Notice, Section, Switch } from "../ui";
import { Choice } from "./Choice";
import { Setting, canWrite } from "./Setting";

/** Game mode, the audio mode and multipoint; where the model shares one state between the last two, the UI says so. */
export function ConnectionControl() {
  const game = reported("gameMode");
  const mode = reported("audioMode");
  const multi = reported("multipoint");
  const m = () => model();
  const any = () => offers(m(), "gameMode") || offers(m(), "audioMode") || offers(m(), "multipoint");
  const coupled = () => audioMultipointCoupled(m());
  return (
    <If when={any()}>
      <Section title={t("connection.title")} testID="connection">
        <If when={offers(m(), "gameMode")}>
          <Setting
            cap="gameMode"
            icon="gamepad"
            title={t("connection.game")}
            description={t("connection.gameHint")}
            unreported={game() == null}
            trailing={
              <Switch
                checked={game() === true}
                accessibilityLabel={t("connection.game")}
                disabled={!canWrite()}
                testID="game-mode"
                onChange={(enabled) => void write({ kind: "setGameMode", enabled })}
              />
            }
          />
        </If>
        <If when={offers(m(), "audioMode") && m()!.audioModes.length > 0}>
          <Setting cap="audioMode" icon="bluetooth" title={t("connection.audio")} unreported={mode() == null}>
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
        </If>
        <If when={offers(m(), "multipoint")}>
          <Setting
            cap="multipoint"
            icon="link"
            title={t("connection.multipoint")}
            description={t("connection.multipointHint")}
            unreported={multi() == null}
            trailing={
              <Switch
                checked={multi() === true}
                accessibilityLabel={t("connection.multipoint")}
                disabled={!canWrite()}
                testID="multipoint"
                onChange={(enabled) => void write({ kind: "setMultipoint", enabled })}
              />
            }
          />
        </If>
      </Section>
      <If when={coupled()}>
        <Notice variant="info" testID="coupling" title={t("connection.coupledTitle")} description={t("connection.coupledBody")} />
      </If>
    </If>
  );
}
