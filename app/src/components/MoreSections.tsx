import { Text, View } from "nsh";
import { t } from "nsh/i18n";
import type { Cap, ModelView, NoiseModeName, SideName, SlotAction, ValuesView } from "openrose";
import { named } from "../i18n";
import { offers } from "../rose/model";
import { model, reported, write } from "../rose/store";
import type { Command } from "../rose/commands";
import { Badge, Button, Row, Section, Select, Switch, confirm, type IconName } from "../ui";
import { Choice } from "./Choice";
import { Setting, canWrite } from "./Setting";

/** A boolean capability: a row with a switch. */
function ToggleSetting(props: {
  cap: Cap;
  value: keyof ValuesView;
  command: "setEarDetection" | "setEarAdaptive" | "setHideSearch" | "setTouchEnabled" | "setTapEnabled" | "setSpatialAudio" | "setIndependentMicActive" | "setIndependentMicMode";
  icon: IconName;
  title: string;
  description?: string;
}) {
  const value = reported(props.value) as () => boolean | null | undefined;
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
          disabled={!canWrite()}
          testID={`toggle-${props.command}`}
          onChange={(enabled) => void write({ kind: props.command, enabled } as Command)}
        />
      }
    />
  );
}

const sideKey = (model: ModelView | null, side: SideName) =>
  model?.earType === "head" ? (side === "left" ? "side.first" : "side.second") : `side.${side}`;

/** Per-slot action binding (touch gestures or tap gestures): one select per slot the model lets the user bind. */
function SlotBindings(props: { cap: "touchActions" | "tapControl"; actions: () => SlotAction[] | null | undefined }) {
  const m = () => model();
  const command = props.cap === "touchActions" ? "setTouchAction" : "setTapAction";
  const sides = () => [...new Set((m()?.touchSlots ?? []).map((s) => s.side))];
  return (
    <Each of={sides()} key={(side) => side}>
      {(side) => (
        <Section title={t(sideKey(m(), side()))} testID={`slots-${side()}`}>
          <Each
            of={(m()?.touchSlots ?? []).filter((s) => s.side === side())}
            key={(slot) => `${slot.side}-${slot.gesture}`}
          >
            {(slot) => (
              <Row
                title={t(`gesture.${slot().gesture}`)}
                testID={`slot-${slot().side}-${slot().gesture}`}
                trailing={
                  <View class="w-44">
                    <Select
                      options={(m()?.touchActions ?? []).map((o) => ({ value: o.value, title: named("touch", o.name) }))}
                      value={props.actions()?.find((a) => a.side === slot().side && a.gesture === slot().gesture)?.action ?? null}
                      placeholder={t("choice.placeholder")}
                      accessibilityLabel={`${t(sideKey(m(), side()))} ${t(`gesture.${slot().gesture}`)}`}
                      disabled={!canWrite()}
                      onChange={(value) => void write({ kind: command, side: slot().side, gesture: slot().gesture, value })}
                    />
                  </View>
                }
              />
            )}
          </Each>
        </Section>
      )}
    </Each>
  );
}

/** Touch controls: the switch, then the action of every slot. */
export function TouchSection() {
  const m = () => model();
  const actions = reported("touchActions");
  return (
    <If when={offers(m(), "touchEnabled") || offers(m(), "touchActions")}>
      <View class="gap-4" testID="touch">
        <Section title={t("touch.title")}>
          <If when={offers(m(), "touchEnabled")}>
            <ToggleSetting cap="touchEnabled" value="touchEnabled" command="setTouchEnabled" icon="hand" title={t("touch.enabled")} />
          </If>
          <If when={offers(m(), "touchActions")}>
            <Setting cap="touchActions" icon="sliders" title={t("touch.actions")} description={t("touch.actionsHint")} unreported={actions() == null} />
          </If>
        </Section>
        <If when={offers(m(), "touchActions")}>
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
          <ToggleSetting cap="tapControl" value="tapEnabled" command="setTapEnabled" icon="hand" title={t("tap.enabled")} />
        </Section>
        <SlotBindings cap="tapControl" actions={actions} />
      </View>
    </If>
  );
}

/** The modes the touch cycle steps through: one switch per mode the model offers. */
export function AncCycleSection() {
  const m = () => model();
  const cycle = reported("ancCycle");
  return (
    <If when={offers(m(), "ancCycle") && (m()?.noiseModes.length ?? 0) > 0}>
      <Section title={t("cycle.title")} testID="anc-cycle">
        <Setting cap="ancCycle" icon="refresh" title={t("cycle.modes")} description={t("cycle.hint")} unreported={cycle() == null}>
          <View class="gap-1">
            <Each of={m()?.noiseModes ?? []} key={(mode) => mode}>
              {(mode) => (
                <View class="min-h-8 flex-row items-center justify-between">
                  <Text class="text-sm text-foreground">{named("noise", mode())}</Text>
                  <Switch
                    checked={cycle()?.includes(mode()) === true}
                    accessibilityLabel={named("noise", mode())}
                    disabled={!canWrite() || cycle() == null}
                    testID={`cycle-${mode()}`}
                    onChange={(on) => {
                      const current: NoiseModeName[] = cycle() ?? [];
                      const modes = on ? [...current, mode()] : current.filter((x) => x !== mode());
                      void write({ kind: "setAncCycle", modes });
                    }}
                  />
                </View>
              )}
            </Each>
          </View>
        </Setting>
      </Section>
    </If>
  );
}

/** Prompt volume and language. */
export function PromptSection() {
  const m = () => model();
  const volume = reported("promptVolume");
  const language = reported("promptLanguage");
  return (
    <If when={offers(m(), "promptVolume") || offers(m(), "promptLanguage")}>
      <Section title={t("prompt.title")} testID="prompt">
        <If when={offers(m(), "promptVolume") && (m()?.promptVolumeLevels.length ?? 0) > 0}>
          <Setting cap="promptVolume" icon="volume" title={t("prompt.volume")} unreported={volume() == null}>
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
        <If when={offers(m(), "promptLanguage")}>
          <Setting cap="promptLanguage" icon="languages" title={t("prompt.language")} unreported={language() == null}>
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
        </If>
      </Section>
    </If>
  );
}

/** Wearing and listening options that are a single switch each. */
export function WearSection() {
  const m = () => model();
  const any = () =>
    ["earDetection", "earAdaptive", "hideSearch", "independentMic"].some((c) => offers(m(), c as Cap));
  return (
    <If when={any()}>
      <Section title={t("wear.title")} testID="wear">
        <If when={offers(m(), "earDetection")}>
          <ToggleSetting cap="earDetection" value="earDetection" command="setEarDetection" icon="ear" title={t("wear.earDetection")} description={t("wear.earDetectionHint")} />
        </If>
        <If when={offers(m(), "earAdaptive")}>
          <ToggleSetting cap="earAdaptive" value="earAdaptive" command="setEarAdaptive" icon="ear" title={t("wear.earAdaptive")} />
        </If>
        <If when={offers(m(), "hideSearch")}>
          <ToggleSetting cap="hideSearch" value="hideSearch" command="setHideSearch" icon="search" title={t("wear.hideSearch")} description={t("wear.hideSearchHint")} />
        </If>
        <If when={offers(m(), "independentMic")}>
          <ToggleSetting cap="independentMic" value="independentMicActive" command="setIndependentMicActive" icon="volume" title={t("wear.micActive")} />
          <ToggleSetting cap="independentMic" value="independentMicMode" command="setIndependentMicMode" icon="volume" title={t("wear.micMode")} />
        </If>
      </Section>
    </If>
  );
}

/** Spatial audio: the switch, head tracking and the content profile. */
export function SpatialSection() {
  const m = () => model();
  const on = reported("spatialAudio");
  const mode = reported("spatialMode");
  const content = reported("spatialContent");
  return (
    <If when={offers(m(), "spatialAudio")}>
      <Section title={t("spatial.title")} testID="spatial">
        <ToggleSetting cap="spatialAudio" value="spatialAudio" command="setSpatialAudio" icon="headphones" title={t("spatial.enabled")} />
        <If when={on() === true}>
          <Setting cap="spatialAudio" icon="sliders" title={t("spatial.mode")} unreported={mode() == null} testID="spatial-mode">
            <Choice
              options={(["off", "fixed", "headTracking"] as const).map((value) => ({ value, label: named("spatial", value) }))}
              value={mode() ?? null}
              accessibilityLabel={t("spatial.mode")}
              placeholder={t("choice.placeholder")}
              disabled={!canWrite()}
              onChange={(value) => void write({ kind: "setSpatialMode", spatialMode: value })}
            />
          </Setting>
          <Setting cap="spatialAudio" icon="layout" title={t("spatial.content")} unreported={content() == null} testID="spatial-content">
            <Choice
              options={(["music", "movie", "game", "tv"] as const).map((value) => ({ value, label: named("spatial", value) }))}
              value={content() ?? null}
              accessibilityLabel={t("spatial.content")}
              placeholder={t("choice.placeholder")}
              disabled={!canWrite()}
              onChange={(value) => void write({ kind: "setSpatialContent", spatialContent: value })}
            />
          </Setting>
        </If>
      </Section>
    </If>
  );
}

/** Gain level and hearing protection: reported values the registry gives no option list for, so shown, not edited. */
export function ReadOnlySection() {
  const m = () => model();
  const gain = reported("gainLevel");
  const protection = reported("hearingProtection");
  return (
    <If when={offers(m(), "gainLevel") || offers(m(), "hearingProtection")}>
      <Section title={t("level.title")} footer={t("level.footer")} testID="levels">
        <If when={offers(m(), "gainLevel")}>
          <Row icon="volume" title={t("level.gain")} trailing={<Text class="text-sm tabular-nums text-muted-foreground">{String(gain() ?? "—")}</Text>} />
        </If>
        <If when={offers(m(), "hearingProtection")}>
          <Row icon="ear" title={t("level.protection")} trailing={<Text class="text-sm tabular-nums text-muted-foreground">{String(protection() ?? "—")}</Text>} />
        </If>
      </Section>
    </If>
  );
}

/** Find device: ring an earbud or stop; asks first because the tone is loud. */
export function FindSection() {
  const m = () => model();
  const left = reported("findLeft");
  const right = reported("findRight");
  const ring = async (target: "left" | "right" | "both") => {
    const ok = await confirm({
      title: t("find.confirmTitle"),
      description: t("find.confirmBody"),
      confirmLabel: t("find.ring"),
      cancelLabel: t("cancel"),
    });
    if (ok) void write({ kind: "findDevice", target });
  };
  const ringing = () => left() === true || right() === true;
  return (
    <If when={offers(m(), "findDevice")}>
      <Section title={t("find.title")} testID="find">
        <Setting
          cap="findDevice"
          icon="bell"
          title={t("find.device")}
          description={t("find.hint")}
          trailing={
            <If when={ringing()}>
              <Badge variant="primary" icon="bell" testID="ringing">{t("find.ringing")}</Badge>
            </If>
          }
        >
          <View class="flex-row flex-wrap gap-2">
            <Button variant="outline" size="sm" disabled={!canWrite()} testID="find-left" onPress={() => void ring("left")}>{t("find.left")}</Button>
            <Button variant="outline" size="sm" disabled={!canWrite()} testID="find-right" onPress={() => void ring("right")}>{t("find.right")}</Button>
            <Button variant="outline" size="sm" disabled={!canWrite()} testID="find-both" onPress={() => void ring("both")}>{t("find.both")}</Button>
            <Button variant="secondary" size="sm" disabled={!canWrite()} testID="find-stop" onPress={() => void write({ kind: "findDevice", target: "stop" })}>{t("find.stop")}</Button>
          </View>
        </Setting>
      </Section>
    </If>
  );
}
