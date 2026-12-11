import { View } from "nsh";
import { t } from "nsh/i18n";
import { Badge, Spinner, type BadgeVariant } from "shadcn-nsh";
import { colors, type Tone } from "shadcn-nsh/theme";
import { progress, type Progress } from "../rose/store";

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
        <Badge variant={look().variant} tone={look().tone} testID="phase">
          {t(`phase.${progress()}`)}
        </Badge>
      }
    >
      <View testID="phase" class="flex-row items-center gap-1.5">
        <Spinner size="sm" tint={colors.mutedForeground} />
        <Badge tone="neutral">{t("phase.connecting")}</Badge>
      </View>
    </If>
  );
}
