import { signal, Text, View } from "nsh";
import { t } from "nsh/i18n";
import { AudioLines, SlidersHorizontal, Volume2 } from "nsh-icon-lucide";
import { HorizontalDivider, VerticalSlider } from "nsh-miuix";
import { named } from "../i18n";
import { offers } from "../rose/model";
import { useSource } from "../rose/source";
import { Section } from "../ui";
import { Choice } from "./Choice";
import { Setting } from "./Setting";

const BASS_BOOST_PRESET = 5;

/** The EQ preset, when the model offers presets: on the home and in the quick panel. */
export function EqPresetSetting() {
  const src = useSource();
  const model = src.model;
  const preset = src.reported("eqPreset");
  const bass = src.reported("bassBoost");
  const pick = (value: number) => {
    const levels = model()?.bassBoostLevels ?? [];
    if (value === BASS_BOOST_PRESET && offers(model(), "bassBoost") && levels.length > 0) {
      void src.write({ kind: "setBassBoost", value: bass() ?? levels[0] });
    } else {
      void src.write({ kind: "setEqPreset", value });
    }
  };
  return (
    <If when={offers(model(), "eqPreset") && model()!.eqPresets.length > 0}>
      <Setting cap="eqPreset" icon={AudioLines} title={t("eq.preset")} unreported={preset() == null}>
        <Choice
          options={(model()?.eqPresets ?? []).map((o) => ({ value: o.value, label: named("eq", o.name) }))}
          value={preset() ?? null}
          accessibilityLabel={t("eq.preset")}
          placeholder={t("choice.placeholder")}
          disabled={!src.canWrite()}
          testID="eq-preset"
          onChange={pick}
        />
      </Setting>
    </If>
  );
}

/** EQ presets, the custom EQ bands and bass boost, as the model offers them; of a remote session, without the bands. */
export function EqControl() {
  const src = useSource();
  const bands = src.reported("customEq");
  const bass = src.reported("bassBoost");
  const m = () => src.model();
  const draft = signal<number[] | null>(null);
  const dragging = signal(false);
  const shown = () => ((dragging() || src.isPending("customEq")) && draft()) || bands() || [];
  const hasPreset = () => offers(m(), "eqPreset") && m()!.eqPresets.length > 0;
  const hasCustom = () => !src.remote && offers(m(), "customEq");
  const hasBass = () => offers(m(), "bassBoost") && m()!.bassBoostLevels.length > 0;
  const any = () => hasPreset() || hasCustom() || hasBass();
  return (
    <If when={any()}>
      <Section title={t("eq.title")} testID="eq" padded>
        <View class="gap-3">
          <EqPresetSetting />
          <If when={hasCustom()}>
            <>
              <If when={hasPreset()}>
                <HorizontalDivider inset={0} />
              </If>
              <Setting
                cap="customEq"
                icon={SlidersHorizontal}
                title={t("eq.custom")}
                description={t("eq.customHint")}
                unreported={bands() == null}
              >
                <View class="flex-row items-center justify-between gap-1 pt-1" testID="eq-bands">
                  <Each of={shown().map((gain, index) => ({ gain, index }))} key={(band) => band.index}>
                    {(band) => (
                      <View class="items-center gap-1.5">
                        <Text class="text-xs tabular-nums text-muted-foreground">
                          {`${band().gain > 0 ? "+" : ""}${band().gain}`}
                        </Text>
                        <VerticalSlider
                          min={-6}
                          max={6}
                          steps={12}
                          height={120}
                          value={band().gain}
                          accessibilityLabel={t("eq.band", { n: band().index + 1 })}
                          disabled={!src.canWrite()}
                          onChange={({ value }) => {
                            dragging.set(true);
                            draft.set(shown().map((g, i) => (i === band().index ? Math.round(value) : g)));
                          }}
                          onChangeEnd={({ value }) => {
                            const gains = shown().map((g, i) => (i === band().index ? Math.round(value) : g));
                            draft.set(gains);
                            dragging.set(false);
                            void src.write({ kind: "setCustomEq", gains });
                          }}
                        />
                        <Text class="text-xs text-muted-foreground">{band().index + 1}</Text>
                      </View>
                    )}
                  </Each>
                </View>
              </Setting>
            </>
          </If>
          <If when={hasBass()}>
            <>
              <If when={hasPreset() || hasCustom()}>
                <HorizontalDivider inset={0} />
              </If>
              <Setting cap="bassBoost" icon={Volume2} title={t("eq.bass")} unreported={bass() == null}>
                <Choice
                  options={(m()?.bassBoostLevels ?? []).map((value) => ({ value, label: String(value) }))}
                  value={bass() ?? null}
                  accessibilityLabel={t("eq.bass")}
                  placeholder={t("choice.placeholder")}
                  disabled={!src.canWrite()}
                  onChange={(value) => void src.write({ kind: "setBassBoost", value })}
                />
              </Setting>
            </>
          </If>
        </View>
      </Section>
    </If>
  );
}
