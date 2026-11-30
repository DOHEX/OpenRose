import { Text, View } from "nsh";
import { t } from "nsh/i18n";
import { progress, type Progress } from "../rose/store";
import { Badge, Spinner, type BadgeVariant } from "../ui";

const looks: Record<Progress, { variant: BadgeVariant; icon?: "circle-check" | "bluetooth-connected" | "circle-x" }> = {
  idle: { variant: "outline" },
  connecting: { variant: "neutral" },
  connected: { variant: "primary", icon: "bluetooth-connected" },
  loaded: { variant: "success", icon: "circle-check" },
  lost: { variant: "destructive", icon: "circle-x" },
  failed: { variant: "destructive", icon: "circle-x" },
};

/** The session's phase in words: connecting, connected, loaded. Never colour alone. */
export function PhaseBadge() {
  const look = () => looks[progress()];
  return (
    <If
      when={progress() === "connecting"}
      else={
        <Badge variant={look().variant} icon={look().icon} testID="phase">
          {t(`phase.${progress()}`)}
        </Badge>
      }
    >
      <View testID="phase" class="flex-row items-center gap-1.5 rounded-(--radius-sm) bg-muted px-1.5 py-0.5">
        <Spinner size="xs" label={t("phase.connecting")} />
        <Text class="text-xs font-medium text-muted-foreground">{t("phase.connecting")}</Text>
      </View>
    </If>
  );
}
