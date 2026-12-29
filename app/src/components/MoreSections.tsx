import { Text, View } from "nsh";
import { t } from "nsh/i18n";
import { BasicComponent, DropdownPreference, HorizontalDivider, Icon, SwitchPreference } from "nsh-miuix";
import type { Cap, ModelView, NoiseModeName, SideName, SlotAction, ValuesView } from "openrose";
import { named } from "../app/i18n";
import type { Command } from "../rose/commands";
import { offers, spatialTuning } from "../rose/model";
import { useSource } from "../rose/source";
import { model, reported, write } from "../rose/store";
import { Section } from "../ui";
import { canWrite, Setting, SettingChoice, SettingSwitch } from "./Setting";
import { WriteStatus } from "./WriteStatus";

function ToggleSetting(props: {
  cap: Cap;
  value: keyof ValuesView;
  command:
    | "setEarDetection"
    | "setEarAdaptive"
    | "setHideSearch"
    | "setTouchEnabled"
    | "setTapEnabled"
    | "setSpatialAudio"
    | "setIndependentMicActive"
    | "setIndependentMicMode";
  icon: string;
  title: string;
  description?: string;
}) {
  const src = useSource();
  const value = src.reported(props.value) as () => boolean | null | undefined;
  return (
    <SettingSwitch
      cap={props.cap}
      icon={props.icon}
      title={props.title}
      description={props.description}
      checked={value() === true}
      unreported={value() == null}
      disabled={!src.canWrite()}
      testID={`toggle-${props.command}`}
      onChange={(enabled) => void src.write({ kind: props.command, enabled } as Command)}
    />
  );
}

const sideKey = (model: ModelView | null, side: SideName) =>
  model?.earType === "head"
    ? side === "left"
      ? ("side.first" as const)
      : ("side.second" as const)
    : (`side.${side}` as const);

function SlotBindings(props: { cap: "touchActions" | "tapControl"; actions: () => SlotAction[] | null | undefined }) {
  const m = () => model();
  const command = props.cap === "touchActions" ? "setTouchAction" : "setTapAction";
  const sides = () => [...new Set((m()?.touchSlots ?? []).map((s) => s.side))];
  return (
    <Each of={sides()} key={(side) => side}>
      {(side) => {
        const slots = () =>
          (m()?.touchSlots ?? []).filter(
            (s) => s.side === side() && (props.cap === "touchActions" || s.gesture === "double" || s.gesture === "triple"),
          );
        return (
          <Section title={t(sideKey(m(), side()))} testID={`slots-${side()}`}>
            <Each of={slots()} key={(slot) => `${slot.side}-${slot.gesture}`}>
              {(slot, index) => {
                const selectedValue = () =>
                  props.actions()?.find((a) => a.side === slot().side && a.gesture === slot().gesture)?.action;
                return (
                  <>
                    <If when={index() > 0}>
                      <HorizontalDivider />
                    </If>
                    <DropdownPreference
                      testID={`slot-${slot().side}-${slot().gesture}`}
                      title={t(`gesture.${slot().gesture}`)}
                      items={(m()?.touchActions ?? []).map((o) => ({
                        value: String(o.value),
                        title: named("touch", o.name),
                      }))}
                      value={selectedValue() == null ? null : String(selectedValue())}
                      placeholder={t("choice.placeholder")}
                      disabled={!canWrite()}
                      accessibilityLabel={`${t(sideKey(m(), side()))} ${t(`gesture.${slot().gesture}`)}`}
                      onChange={({ value }) => {
                        const picked = (m()?.touchActions ?? []).find((o) => String(o.value) === value);
                        if (picked) {
                          void write({
                            kind: command,
                            side: slot().side,
                            gesture: slot().gesture,
                            value: picked.value,
                          });
                        }
                      }}
                    />
                  </>
                );
              }}
            </Each>
          </Section>
        );
      }}
    </Each>
  );
}

/** Touch controls: the switch, then the action of every slot. */
export function TouchSection() {
  const m = () => model();
  const actions = reported("touchActions");
  const hasToggle = () => offers(m(), "touchEnabled");
  const hasActions = () => offers(m(), "touchActions");
  return (
    <If when={hasToggle() || hasActions()}>
      <View class="gap-3" testID="touch">
        <Section title={t("touch.title")}>
          <If when={hasToggle()}>
            <ToggleSetting
              cap="touchEnabled"
              value="touchEnabled"
              command="setTouchEnabled"
              icon="TouchHaptics"
              title={t("touch.enabled")}
            />
          </If>
          <If when={hasActions()}>
            <>
              <If when={hasToggle()}>
                <HorizontalDivider />
              </If>
              <Setting
                cap="touchActions"
                icon="Tune"
                title={t("touch.actions")}
                description={t("touch.actionsHint")}
                unreported={actions() == null}
              />
            </>
          </If>
        </Section>
        <If when={hasActions()}>
          <SlotBindings cap="touchActions" actions={actions} />
        </If>
      </View>
    </If>
  );
}

/** Tap control, for models that have it apart from touch. */
export function TapSection() {
  const m = () => model();
  const actions = reported("tapActions");
  return (
    <If when={offers(m(), "tapControl")}>
      <View class="gap-3" testID="tap">
        <Section title={t("tap.title")}>
          <ToggleSetting
            cap="tapControl"
            value="tapEnabled"
            command="setTapEnabled"
            icon="TouchHaptics"
            title={t("tap.enabled")}
          />
        </Section>
        <SlotBindings cap="tapControl" actions={actions} />
      </View>
    </If>
  );
}

/** The modes the touch cycle steps through: one switch per mode the model offers. */
export function AncCycleSection() {
  const src = useSource();
  const m = () => model();
  const cycle = reported("ancCycle");
  const hasFooter = () =>
    (cycle() == null && src.loaded()) || src.writeOf("ancCycle") != null || src.isPending("ancCycle");
  return (
    <If when={offers(m(), "ancCycle") && (m()?.noiseModes.length ?? 0) > 0}>
      <Section title={t("cycle.title")} testID="anc-cycle">
        <View testID="setting-ancCycle">
          <BasicComponent
            interactive={false}
            title={t("cycle.modes")}
            summary={t("cycle.hint")}
            startAction={
              <View class="size-6 items-center justify-center">
                <Icon name="Refresh" pixelSize={20} class="text-muted-foreground" />
              </View>
            }
          />
          <Each of={m()?.noiseModes ?? []} key={(mode) => mode}>
            {(mode) => (
              <>
                <HorizontalDivider />
                <SwitchPreference
                  testID={`cycle-${mode()}`}
                  title={named("noise", mode())}
                  checked={cycle()?.includes(mode()) === true}
                  accessibilityLabel={named("noise", mode())}
                  disabled={!canWrite() || cycle() == null}
                  onChange={({ checked }) => {
                    const current: NoiseModeName[] = cycle() ?? [];
                    const modes = checked ? [...current, mode()] : current.filter((x) => x !== mode());
                    void write({ kind: "setAncCycle", modes });
                  }}
                />
              </>
            )}
          </Each>
          <If when={hasFooter()}>
            <View class="gap-2 px-4 pb-3.5 pt-1">
              <If when={cycle() == null && src.loaded()}>
                <Text class="text-xs text-muted-foreground">{t("setting.unreported")}</Text>
              </If>
              <WriteStatus cap="ancCycle" />
            </View>
          </If>
        </View>
      </Section>
    </If>
  );
}

/** Prompt volume and language. */
export function PromptSection() {
  const m = () => model();
  const volume = reported("promptVolume");
  const language = reported("promptLanguage");
  const hasVolume = () => offers(m(), "promptVolume") && (m()?.promptVolumeLevels.length ?? 0) > 0;
  const hasLang = () => offers(m(), "promptLanguage");
  return (
    <If when={hasVolume() || hasLang()}>
      <Section title={t("prompt.title")} testID="prompt">
        <If when={hasVolume()}>
          <SettingChoice
            cap="promptVolume"
            icon="VolumeUp"
            title={t("prompt.volume")}
            options={(m()?.promptVolumeLevels ?? []).map((value) => ({ value, label: String(value) }))}
            value={volume() ?? null}
            placeholder={t("choice.placeholder")}
            unreported={volume() == null}
            disabled={!canWrite()}
            testID="prompt-volume"
            onChange={(value) => void write({ kind: "setPromptVolume", value })}
          />
        </If>
        <If when={hasLang()}>
          <>
            <If when={hasVolume()}>
              <HorizontalDivider />
            </If>
            <SettingChoice
              cap="promptLanguage"
              icon="Translate"
              title={t("prompt.language")}
              options={[
                { value: "chinese" as const, label: t("prompt.chinese") },
                { value: "english" as const, label: t("prompt.english") },
              ]}
              value={language() ?? null}
              placeholder={t("choice.placeholder")}
              unreported={language() == null}
              disabled={!canWrite()}
              onChange={(value) => void write({ kind: "setPromptLanguage", language: value })}
            />
          </>
        </If>
      </Section>
    </If>
  );
}

/** Wearing and listening options that are a single switch each. */
export function WearSection() {
  const m = () => model();
  const hasEarDetection = () => offers(m(), "earDetection");
  const hasEarAdaptive = () => offers(m(), "earAdaptive");
  const hasHideSearch = () => offers(m(), "hideSearch");
  const hasMic = () => offers(m(), "independentMic");
  const any = () => hasEarDetection() || hasEarAdaptive() || hasHideSearch() || hasMic();
  return (
    <If when={any()}>
      <Section title={t("wear.title")} testID="wear">
        <If when={hasEarDetection()}>
          <ToggleSetting
            cap="earDetection"
            value="earDetection"
            command="setEarDetection"
            icon="Earphones"
            title={t("wear.earDetection")}
            description={t("wear.earDetectionHint")}
          />
        </If>
        <If when={hasEarAdaptive()}>
          <>
            <If when={hasEarDetection()}>
              <HorizontalDivider />
            </If>
            <ToggleSetting
              cap="earAdaptive"
              value="earAdaptive"
              command="setEarAdaptive"
              icon="HearingAid"
              title={t("wear.earAdaptive")}
            />
          </>
        </If>
        <If when={hasHideSearch()}>
          <>
            <If when={hasEarDetection() || hasEarAdaptive()}>
              <HorizontalDivider />
            </If>
            <ToggleSetting
              cap="hideSearch"
              value="hideSearch"
              command="setHideSearch"
              icon="SearchDevice"
              title={t("wear.hideSearch")}
              description={t("wear.hideSearchHint")}
            />
          </>
        </If>
        <If when={hasMic()}>
          <>
            <If when={hasEarDetection() || hasEarAdaptive() || hasHideSearch()}>
              <HorizontalDivider />
            </If>
            <ToggleSetting
              cap="independentMic"
              value="independentMicActive"
              command="setIndependentMicActive"
              icon="Microphone"
              title={t("wear.micActive")}
            />
            <HorizontalDivider />
            <ToggleSetting
              cap="independentMic"
              value="independentMicMode"
              command="setIndependentMicMode"
              icon="Microphone"
              title={t("wear.micMode")}
            />
          </>
        </If>
      </Section>
    </If>
  );
}

/** Spatial audio: the switch, head tracking and the content profile. */
export function SpatialSection() {
  const src = useSource();
  const m = src.model;
  const on = src.reported("spatialAudio");
  const mode = src.reported("spatialMode");
  const content = src.reported("spatialContent");
  return (
    <If when={offers(m(), "spatialAudio")}>
      <Section title={t("spatial.title")} testID="spatial">
        <ToggleSetting
          cap="spatialAudio"
          value="spatialAudio"
          command="setSpatialAudio"
          icon="MusicAudio"
          title={t("spatial.enabled")}
        />
        <If when={on() === true && spatialTuning(m())}>
          <>
            <HorizontalDivider />
            <SettingChoice
              cap="spatialAudio"
              icon="Tune"
              title={t("spatial.mode")}
              options={(["off", "fixed", "headTracking"] as const).map((value) => ({
                value,
                label: named("spatial", value),
              }))}
              value={mode() ?? null}
              placeholder={t("choice.placeholder")}
              unreported={mode() == null}
              disabled={!src.canWrite()}
              rowTestID="spatial-mode"
              onChange={(value) => void src.write({ kind: "setSpatialMode", spatialMode: value })}
            />
            <HorizontalDivider />
            <SettingChoice
              cap="spatialAudio"
              icon="CinematicEffect"
              title={t("spatial.content")}
              options={(["music", "movie", "game", "tv"] as const).map((value) => ({
                value,
                label: named("spatial", value),
              }))}
              value={content() ?? null}
              placeholder={t("choice.placeholder")}
              unreported={content() == null}
              disabled={!src.canWrite()}
              rowTestID="spatial-content"
              onChange={(value) => void src.write({ kind: "setSpatialContent", spatialContent: value })}
            />
          </>
        </If>
      </Section>
    </If>
  );
}

const GAIN_LEVELS = [0, 1, 2];
const PROTECTION_LEVELS = [0, 1, 2, 3, 4, 5, 6];

/** Gain level and hearing protection, as the model offers them. */
export function LevelsSection() {
  const m = () => model();
  const gain = reported("gainLevel");
  const protection = reported("hearingProtection");
  const hasGain = () => offers(m(), "gainLevel");
  const hasProtection = () => offers(m(), "hearingProtection");
  return (
    <If when={hasGain() || hasProtection()}>
      <Section title={t("level.title")} testID="levels">
        <If when={hasGain()}>
          <SettingChoice
            cap="gainLevel"
            icon="Sound"
            title={t("level.gain")}
            options={GAIN_LEVELS.map((value) => ({ value, label: String(value + 1) }))}
            value={gain() ?? null}
            placeholder={t("choice.placeholder")}
            unreported={gain() == null}
            disabled={!canWrite()}
            testID="gain-level"
            onChange={(value) => void write({ kind: "setGainLevel", value })}
          />
        </If>
        <If when={hasProtection()}>
          <>
            <If when={hasGain()}>
              <HorizontalDivider />
            </If>
            <SettingChoice
              cap="hearingProtection"
              icon="HearingAid"
              title={t("level.protection")}
              options={PROTECTION_LEVELS.map((value) => ({ value, label: String(value) }))}
              value={protection() ?? null}
              placeholder={t("choice.placeholder")}
              unreported={protection() == null}
              disabled={!canWrite()}
              testID="hearing-protection"
              onChange={(value) => void write({ kind: "setHearingProtection", value })}
            />
          </>
        </If>
      </Section>
    </If>
  );
}

export { FindSection } from "./FindDevice";
