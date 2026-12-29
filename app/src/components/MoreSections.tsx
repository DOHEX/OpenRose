import { Text, View } from "nsh";
import { t } from "nsh/i18n";
import { Icon } from "nsh-icon";
import { Bell, Ear, Hand, Headphones, Languages, PanelsTopLeft, RefreshCw, Search, SlidersHorizontal, Volume2 } from "nsh-icon-lucide";
import { BasicComponent, Button, DropdownPreference, HorizontalDivider, Switch, SwitchPreference } from "nsh-miuix";
import type { Cap, FindTargetName, ModelView, NoiseModeName, SideName, SlotAction, ValuesView } from "openrose";
import { named } from "../i18n";
import type { Command } from "../rose/commands";
import { offers, spatialTuning } from "../rose/model";
import { useSource } from "../rose/source";
import { model, reported, write } from "../rose/store";
import { confirm, Section, StatusBadge } from "../ui";
import { Choice } from "./Choice";
import { Setting, canWrite } from "./Setting";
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
    <Setting
      cap={props.cap}
      icon={props.icon}
      title={props.title}
      description={props.description}
      unreported={value() == null}
      trailing={
        <Switch
          checked={value() === true}
          accessibilityLabel={props.title}
          disabled={!src.canWrite()}
          testID={`toggle-${props.command}`}
          onChange={({ checked }) => void src.write({ kind: props.command, enabled: checked } as Command)}
        />
      }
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
          <Section title={t(sideKey(m(), side()))} testID={`slots-${side()}`} padded={false}>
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
      <View class="gap-4" testID="touch">
        <Section title={t("touch.title")}>
          <View class="gap-3">
            <If when={hasToggle()}>
              <ToggleSetting
                cap="touchEnabled"
                value="touchEnabled"
                command="setTouchEnabled"
                icon={Hand}
                title={t("touch.enabled")}
              />
            </If>
            <If when={hasActions()}>
              <>
                <If when={hasToggle()}>
                  <HorizontalDivider inset={0} />
                </If>
                <Setting
                  cap="touchActions"
                  icon={SlidersHorizontal}
                  title={t("touch.actions")}
                  description={t("touch.actionsHint")}
                  unreported={actions() == null}
                />
              </>
            </If>
          </View>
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
      <View class="gap-4" testID="tap">
        <Section title={t("tap.title")}>
          <ToggleSetting
            cap="tapControl"
            value="tapEnabled"
            command="setTapEnabled"
            icon={Hand}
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
      <Section title={t("cycle.title")} testID="anc-cycle" padded={false}>
        <View testID="setting-ancCycle">
          <BasicComponent
            interactive={false}
            title={t("cycle.modes")}
            summary={t("cycle.hint")}
            startAction={
              <View class="size-6 items-center justify-center">
                <Icon icon={RefreshCw} size={20} class="text-muted-foreground" />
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
        <View class="gap-3">
          <If when={hasVolume()}>
            <Setting cap="promptVolume" icon={Volume2} title={t("prompt.volume")} unreported={volume() == null}>
              <Choice
                options={(m()?.promptVolumeLevels ?? []).map((value) => ({ value, label: String(value) }))}
                value={volume() ?? null}
                accessibilityLabel={t("prompt.volume")}
                placeholder={t("choice.placeholder")}
                disabled={!canWrite()}
                testID="prompt-volume"
                onChange={(value) => void write({ kind: "setPromptVolume", value })}
              />
            </Setting>
          </If>
          <If when={hasLang()}>
            <>
              <If when={hasVolume()}>
                <HorizontalDivider inset={0} />
              </If>
              <Setting cap="promptLanguage" icon={Languages} title={t("prompt.language")} unreported={language() == null}>
                <Choice
                  options={[
                    { value: "chinese" as const, label: t("prompt.chinese") },
                    { value: "english" as const, label: t("prompt.english") },
                  ]}
                  value={language() ?? null}
                  accessibilityLabel={t("prompt.language")}
                  placeholder={t("choice.placeholder")}
                  disabled={!canWrite()}
                  onChange={(value) => void write({ kind: "setPromptLanguage", language: value })}
                />
              </Setting>
            </>
          </If>
        </View>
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
        <View class="gap-3">
          <If when={hasEarDetection()}>
            <ToggleSetting
              cap="earDetection"
              value="earDetection"
              command="setEarDetection"
              icon={Ear}
              title={t("wear.earDetection")}
              description={t("wear.earDetectionHint")}
            />
          </If>
          <If when={hasEarAdaptive()}>
            <>
              <If when={hasEarDetection()}>
                <HorizontalDivider inset={0} />
              </If>
              <ToggleSetting
                cap="earAdaptive"
                value="earAdaptive"
                command="setEarAdaptive"
                icon={Ear}
                title={t("wear.earAdaptive")}
              />
            </>
          </If>
          <If when={hasHideSearch()}>
            <>
              <If when={hasEarDetection() || hasEarAdaptive()}>
                <HorizontalDivider inset={0} />
              </If>
              <ToggleSetting
                cap="hideSearch"
                value="hideSearch"
                command="setHideSearch"
                icon={Search}
                title={t("wear.hideSearch")}
                description={t("wear.hideSearchHint")}
              />
            </>
          </If>
          <If when={hasMic()}>
            <>
              <If when={hasEarDetection() || hasEarAdaptive() || hasHideSearch()}>
                <HorizontalDivider inset={0} />
              </If>
              <ToggleSetting
                cap="independentMic"
                value="independentMicActive"
                command="setIndependentMicActive"
                icon={Volume2}
                title={t("wear.micActive")}
              />
              <HorizontalDivider inset={0} />
              <ToggleSetting
                cap="independentMic"
                value="independentMicMode"
                command="setIndependentMicMode"
                icon={Volume2}
                title={t("wear.micMode")}
              />
            </>
          </If>
        </View>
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
        <View class="gap-3">
          <ToggleSetting
            cap="spatialAudio"
            value="spatialAudio"
            command="setSpatialAudio"
            icon={Headphones}
            title={t("spatial.enabled")}
          />
          <If when={on() === true && spatialTuning(m())}>
            <>
              <HorizontalDivider inset={0} />
              <Setting
                cap="spatialAudio"
                icon={SlidersHorizontal}
                title={t("spatial.mode")}
                unreported={mode() == null}
                testID="spatial-mode"
              >
                <Choice
                  options={(["off", "fixed", "headTracking"] as const).map((value) => ({
                    value,
                    label: named("spatial", value),
                  }))}
                  value={mode() ?? null}
                  accessibilityLabel={t("spatial.mode")}
                  placeholder={t("choice.placeholder")}
                  disabled={!src.canWrite()}
                  onChange={(value) => void src.write({ kind: "setSpatialMode", spatialMode: value })}
                />
              </Setting>
              <HorizontalDivider inset={0} />
              <Setting
                cap="spatialAudio"
                icon={PanelsTopLeft}
                title={t("spatial.content")}
                unreported={content() == null}
                testID="spatial-content"
              >
                <Choice
                  options={(["music", "movie", "game", "tv"] as const).map((value) => ({
                    value,
                    label: named("spatial", value),
                  }))}
                  value={content() ?? null}
                  accessibilityLabel={t("spatial.content")}
                  placeholder={t("choice.placeholder")}
                  disabled={!src.canWrite()}
                  onChange={(value) => void src.write({ kind: "setSpatialContent", spatialContent: value })}
                />
              </Setting>
            </>
          </If>
        </View>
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
        <View class="gap-3">
          <If when={hasGain()}>
            <Setting cap="gainLevel" icon={Volume2} title={t("level.gain")} unreported={gain() == null}>
              <Choice
                options={GAIN_LEVELS.map((value) => ({ value, label: String(value + 1) }))}
                value={gain() ?? null}
                accessibilityLabel={t("level.gain")}
                placeholder={t("choice.placeholder")}
                disabled={!canWrite()}
                testID="gain-level"
                onChange={(value) => void write({ kind: "setGainLevel", value })}
              />
            </Setting>
          </If>
          <If when={hasProtection()}>
            <>
              <If when={hasGain()}>
                <HorizontalDivider inset={0} />
              </If>
              <Setting cap="hearingProtection" icon={Ear} title={t("level.protection")} unreported={protection() == null}>
                <Choice
                  options={PROTECTION_LEVELS.map((value) => ({ value, label: String(value) }))}
                  value={protection() ?? null}
                  accessibilityLabel={t("level.protection")}
                  placeholder={t("choice.placeholder")}
                  disabled={!canWrite()}
                  testID="hearing-protection"
                  onChange={(value) => void write({ kind: "setHearingProtection", value })}
                />
              </Setting>
            </>
          </If>
        </View>
      </Section>
    </If>
  );
}

type RingTarget = Exclude<FindTargetName, "stop">;

/**
 * Find device: ring what the model's find targets name, then stop; asks first because the tone is loud. A model with
 * one ring target (a headset or a single unit) gets one ring button, as in RoseLink.
 */
export function FindSection() {
  const src = useSource();
  const m = src.model;
  const rings = () => (m()?.findTargets ?? []).filter((target): target is RingTarget => target !== "stop");
  const left = src.reported("findLeft");
  const right = src.reported("findRight");
  const ring = async (target: RingTarget) => {
    const ok = await confirm({
      title: t("find.confirmTitle"),
      description: src.remote
        ? `${t("find.confirmBody")}${t("find.confirmRemote", { holder: src.holder() ?? "" })}`
        : t("find.confirmBody"),
      confirmLabel: t("find.ring"),
      cancelLabel: t("cancel"),
    });
    if (ok) void src.write({ kind: "findDevice", target });
  };
  const ringing = () => left() === true || right() === true;
  return (
    <If when={offers(m(), "findDevice")}>
      <Section title={t("find.title")} testID="find">
        <Setting
          cap="findDevice"
          icon={Bell}
          title={t("find.device")}
          description={t("find.hint")}
          trailing={
            <If when={ringing()}>
              <StatusBadge tone="primary" testID="ringing">
                {t("find.ringing")}
              </StatusBadge>
            </If>
          }
        >
          <View class="flex-row flex-wrap gap-2">
            <Each of={rings()} key={(target) => target}>
              {(target) => (
                <Button
                  variant="default"
                  size="sm"
                  disabled={!src.canWrite()}
                  testID={`find-${target()}`}
                  onPress={() => void ring(target())}
                >
                  {rings().length === 1 ? t("find.ring") : t(`find.${target()}`)}
                </Button>
              )}
            </Each>
            <Button
              variant="default"
              size="sm"
              disabled={!src.canWrite()}
              testID="find-stop"
              onPress={() => void src.write({ kind: "findDevice", target: "stop" })}
            >
              {t("find.stop")}
            </Button>
          </View>
        </Setting>
      </Section>
    </If>
  );
}
