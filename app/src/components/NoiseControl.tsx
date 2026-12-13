import { LayoutAnimation } from "nsh";
import { t } from "nsh/i18n";
import { Headphones, SlidersHorizontal } from "nsh-icon-lucide";
import { Card, CardContent, CardHeader, CardTitle, Separator } from "shadcn-nsh";
import { named } from "../i18n";
import { offers } from "../rose/model";
import { useSource } from "../rose/source";
import { Choice } from "./Choice";
import { Setting } from "./Setting";

/** Noise mode, and the level of the active mode, from what the model offers. */
export function NoiseControl() {
  const src = useSource();
  const mode = src.reported("noiseMode");
  const anc = src.reported("ancLevel");
  const transparency = src.reported("transparencyLevel");
  const m = () => src.model();
  const levels = () =>
    mode() === "anc" && offers(m(), "ancLevel") && m()!.ancLevels.length
      ? ({ cap: "ancLevel", options: m()!.ancLevels, value: anc() } as const)
      : mode() === "transparency" && offers(m(), "transparencyLevel") && m()!.transparencyLevels.length
        ? ({ cap: "transparencyLevel", options: m()!.transparencyLevels, value: transparency() } as const)
        : null;
  return (
    <If when={offers(m(), "noiseMode")}>
      <Card testID="noise">
        <CardHeader>
          <CardTitle>{t("noise.title")}</CardTitle>
        </CardHeader>
        <CardContent>
          <Setting cap="noiseMode" icon={Headphones} title={t("noise.mode")} unreported={mode() == null}>
            <Choice
              options={(m()?.noiseModes ?? []).map((value) => ({ value, label: named("noise", value) }))}
              value={mode() ?? null}
              accessibilityLabel={t("noise.mode")}
              placeholder={t("choice.placeholder")}
              disabled={!src.canWrite()}
              testID="noise-mode"
              onChange={(value) => {
                LayoutAnimation.easeInEaseOut();
                void src.write({ kind: "setNoiseMode", mode: value });
              }}
            />
          </Setting>
          <If when={levels()}>
            {(l) => (
              <>
                <Separator />
                <Setting
                  cap={l().cap}
                  icon={SlidersHorizontal}
                  title={t(l().cap === "ancLevel" ? "noise.ancLevel" : "noise.transparencyLevel")}
                  description={t("noise.levelHint")}
                  unreported={l().value == null}
                >
                  <Choice
                    options={l().options.map((value) => ({ value, label: String(value) }))}
                    value={l().value ?? null}
                    accessibilityLabel={t(l().cap === "ancLevel" ? "noise.ancLevel" : "noise.transparencyLevel")}
                    placeholder={t("choice.placeholder")}
                    disabled={!src.canWrite()}
                    testID={`level-${l().cap}`}
                    onChange={(value) =>
                      void src.write({ kind: l().cap === "ancLevel" ? "setAncLevel" : "setTransparencyLevel", value })
                    }
                  />
                </Setting>
              </>
            )}
          </If>
        </CardContent>
      </Card>
    </If>
  );
}
