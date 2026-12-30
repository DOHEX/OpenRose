import { Text, View } from "nsh";
import { t } from "nsh/i18n";
import { Icon, ProgressIndicator, ThemeScope, VerticalDivider } from "nsh-miuix";
import type { BatterySlotName, CellView } from "openrose";
import { useSource } from "../rose/source";
import { colors } from "../app/theme";
import { Section, Skeleton } from "../ui";

const LOW_PERCENT = 15;

function chargingIcon(percent: number): string {
  const step = Math.min(100, Math.max(10, Math.round(percent / 10) * 10));
  return `BatteryNew${step}Charging`;
}

type CellState =
  | { kind: "loading" }
  | { kind: "notProvided" }
  | { kind: "invalid"; raw: number }
  | { kind: "level"; percent: number; charging: boolean };

function cellState(cell: CellView | null | undefined, reportedAny: boolean): CellState {
  if (!reportedAny) return { kind: "loading" };
  if (cell == null) return { kind: "notProvided" };
  if (cell.percent == null) return { kind: "invalid", raw: cell.raw };
  return { kind: "level", percent: cell.percent, charging: cell.charging === true };
}

function Cell(props: { slot: BatterySlotName; state: CellState; single: boolean }) {
  const label = () => (props.single ? t("battery.single") : t(`battery.${props.slot}`));
  const level = () => (props.state.kind === "level" ? props.state : null);
  const low = () => (level()?.percent ?? 100) <= LOW_PERCENT;
  const levelStatus = () => {
    const l = level();
    return l?.charging ? t("battery.charging") : low() ? t("battery.low") : null;
  };
  const spoken = () => {
    const s = props.state;
    if (s.kind === "level") {
      const status = levelStatus();
      return status ? `${label()} ${s.percent}% ${status}` : `${label()} ${s.percent}%`;
    }
    return s.kind === "loading"
      ? `${label()} ${t("battery.loading")}`
      : `${label()} ${t(`battery.${s.kind}`)}`;
  };
  const progressTokens = () =>
    level() && low()
      ? { "progress-indicator": colors.destructive }
      : !level()
        ? { "progress-indicator": colors.line }
        : undefined;
  return (
    <View
      testID={`battery-${props.slot}`}
      accessible
      accessibilityLabel={spoken()}
      class="min-w-0 flex-1 gap-2 py-1"
    >
      <Text class="text-xs text-muted-foreground">{label()}</Text>
      <If when={props.state.kind !== "loading"} else={<Skeleton class="h-7 w-16" />}>
        <View class="flex-row items-center gap-1">
          <Text
            class={`text-xl font-semibold tabular-nums ${low() ? "text-destructive" : level() ? "text-foreground" : "text-muted-foreground"}`}
          >
            {level() ? `${level()!.percent}%` : "—"}
          </Text>
          <If when={level()?.charging}>
            <Icon name={chargingIcon(level()!.percent)} pixelSize={16} class="text-success" />
          </If>
          <If when={!level()?.charging && low()}>
            <Icon name="BatteryNew10Normal" pixelSize={16} class="text-destructive" />
          </If>
          <If when={props.state.kind === "invalid" || props.state.kind === "notProvided"}>
            <Text class="min-w-0 flex-1 text-xs text-muted-foreground">
              {t(`battery.${props.state.kind as "invalid" | "notProvided"}`)}
            </Text>
          </If>
        </View>
      </If>
      <ThemeScope tokens={progressTokens()}>
        <ProgressIndicator variant="linear" value={level() ? Math.max(level()!.percent, 2) : 0} />
      </ThemeScope>
    </View>
  );
}

/** Battery of the slots the model reports (left, right, case; or one battery). */
export function BatteryCard() {
  const src = useSource();
  const battery = src.reported("battery");
  const slots = () => src.model()?.batterySlots ?? [];
  const single = () => src.model()?.singleBattery === true;
  return (
    <Section title={t("battery.title")} testID="battery" padded>
      <View class="flex-row gap-3">
        <Each of={slots()} key={(slot) => slot}>
          {(slot) => (
            <>
              <If when={slot() !== slots()[0]}>
                <VerticalDivider />
              </If>
              <Cell
                slot={slot()}
                single={single()}
                state={cellState(battery()?.[slot()], battery() != null || src.loaded())}
              />
            </>
          )}
        </Each>
      </View>
    </Section>
  );
}
