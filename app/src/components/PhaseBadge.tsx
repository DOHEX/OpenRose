import { View } from "nsh";
import { t } from "nsh/i18n";
import { ProgressIndicator } from "nsh-miuix";
import type { Tone } from "../app/theme";
import { progress, type Progress } from "../rose/store";
import { StatusBadge, type BadgeVariant } from "../ui";

const looks: Record<Progress, { variant: BadgeVariant; tone: Tone }> = {
  idle: { variant: "outline", tone: "neutral" },
  connecting: { variant: "default", tone: "neutral" },
  connected: { variant: "default", tone: "primary" },
  loaded: { variant: "default", tone: "success" },
  lost: { variant: "default", tone: "destructive" },
  failed: { variant: "default", tone: "destructive" },
};

/** The session's phase in words: connecting, connected, loaded. */
export function PhaseBadge() {
  const look = () => looks[progress()];
  return (
    <If
      when={progress() === "connecting"}
      else={
        <StatusBadge variant={look().variant} tone={look().tone} testID="phase">
          {t(`phase.${progress()}`)}
        </StatusBadge>
      }
    >
      <View testID="phase" class="flex-row items-center gap-1.5">
        <ProgressIndicator variant="infinite" />
        <StatusBadge tone="neutral">{t("phase.connecting")}</StatusBadge>
      </View>
    </If>
  );
}
