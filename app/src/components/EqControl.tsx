import { signal, Text, View } from "nsh";
import { t } from "nsh/i18n";
import { AudioLines, SlidersHorizontal, Volume2 } from "nsh-icon-lucide";
import { Card, CardContent, CardHeader, CardTitle, Separator, Slider } from "shadcn-nsh";
import { named } from "../i18n";
import { offers } from "../rose/model";
import { isPending, model, reported, write } from "../rose/store";
import { Choice } from "./Choice";
import { Setting, canWrite } from "./Setting";

const BASS_BOOST_PRESET = 5;

/** The EQ preset, when the model offers presets: on the home and in the quick panel. */
export function EqPresetSetting() {
  const preset = reported("eqPreset");
  const bass = reported("bassBoost");
  // RS Common V2 preset 5 is bass boost: it goes out with a level (`2a 05 <level>`), so picking it sends the
  // current bass boost level, or the first one.
  const pick = (value: number) => {
    const levels = model()?.bassBoostLevels ?? [];
    if (value === BASS_BOOST_PRESET && offers(model(), "bassBoost") && levels.length > 0) {
      void write({ kind: "setBassBoost", value: bass() ?? levels[0] });
    } else {
      void write({ kind: "setEqPreset", value });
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
          disabled={!canWrite()}
          testID="eq-preset"
          onChange={pick}
        />
      </Setting>
    </If>
  );
}

/** EQ presets, the custom EQ bands and bass boost, as the model offers them. */
export function EqControl() {
  const bands = reported("customEq");
  const bass = reported("bassBoost");
  const m = () => model();
  // Gains being dragged; sent once, on release, as the whole set. The draft stays while that write is in flight
  // (marked pending) and goes when it ends: then the bands show what the device reported (app/DESIGN.md).
  const draft = signal<number[] | null>(null);
  const dragging = signal(false);
  const shown = () => ((dragging() || isPending("customEq")) && draft()) || bands() || [];
  const hasPreset = () => offers(m(), "eqPreset") && m()!.eqPresets.length > 0;
  const hasCustom = () => offers(m(), "customEq");
  const hasBass = () => offers(m(), "bassBoost") && m()!.bassBoostLevels.length > 0;
  const any = () => hasPreset() || hasCustom() || hasBass();
  return (
    <If when={any()}>
      <Card testID="eq">
        <CardHeader>
          <CardTitle>{t("eq.title")}</CardTitle>
        </CardHeader>
        <CardContent>
          <EqPresetSetting />
          <If when={hasCustom()}>
            <>
              <If when={hasPreset()}>
                <Separator />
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
                        <Slider
                          axis="vertical"
                          min={-6}
                          max={6}
                          value={band().gain}
                          accessibilityLabel={t("eq.band", { n: band().index + 1 })}
                          disabled={!canWrite()}
                          onValueChange={(value) => {
                            if (typeof value === "number") {
                              dragging.set(true);
                              draft.set(shown().map((g, i) => (i === band().index ? value : g)));
                            }
                          }}
                          onValueCommit={(value) => {
                            if (typeof value === "number") {
                              const gains = shown().map((g, i) => (i === band().index ? value : g));
                              draft.set(gains);
                              dragging.set(false);
                              void write({ kind: "setCustomEq", gains });
                            }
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
                <Separator />
              </If>
              <Setting cap="bassBoost" icon={Volume2} title={t("eq.bass")} unreported={bass() == null}>
                <Choice
                  options={(m()?.bassBoostLevels ?? []).map((value) => ({ value, label: String(value) }))}
                  value={bass() ?? null}
                  accessibilityLabel={t("eq.bass")}
                  placeholder={t("choice.placeholder")}
                  disabled={!canWrite()}
                  onChange={(value) => void write({ kind: "setBassBoost", value })}
                />
              </Setting>
            </>
          </If>
        </CardContent>
      </Card>
    </If>
  );
}
