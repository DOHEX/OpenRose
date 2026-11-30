import { Text, View } from "nsh";
import { t } from "nsh/i18n";
import type { BatterySlotName, CellView } from "openrose";
import { model, progress, reported } from "../rose/store";
import { Icon, Section, Skeleton } from "../ui";

/** At or below this the bar turns to the destructive role. */
const LOW_PERCENT = 15;

type CellState =
  | { kind: "loading" }
  /** The report left the slot out: the device does not provide it (a case that reports `FF`). */
  | { kind: "notProvided" }
  /** The slot is in the report with no valid percentage. */
  | { kind: "invalid"; raw: number }
  | { kind: "level"; percent: number; charging: boolean };

function cellState(cell: CellView | null | undefined, reportedAny: boolean): CellState {
  if (!reportedAny) return { kind: "loading" };
  if (cell == null) return { kind: "notProvided" };
  if (cell.percent == null) return { kind: "invalid", raw: cell.raw };
  return { kind: "level", percent: cell.percent, charging: cell.charging === true };
}

/** One battery slot: a number, a bar, and the reason when there is no number. 0% and "unavailable" never look alike. */
function Cell(props: { slot: BatterySlotName; state: CellState; single: boolean }) {
  const label = () => (props.single ? t("battery.single") : t(`battery.${props.slot}`));
  const level = () => (props.state.kind === "level" ? props.state : null);
  const low = () => (level()?.percent ?? 100) <= LOW_PERCENT;
  const spoken = () => {
    const s = props.state;
    return s.kind === "level"
      ? `${label()} ${s.percent}%`
      : s.kind === "loading"
        ? `${label()} ${t("battery.loading")}`
        : `${label()} ${t(`battery.${s.kind}`)}`;
  };
  return (
    <View
      testID={`battery-${props.slot}`}
      accessible
      accessibilityLabel={spoken()}
      class="min-w-0 flex-1 gap-2 px-4 py-3"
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
            <Icon name="battery-charging" size="sm" tone="success" />
          </If>
        </View>
      </If>
      <View class="h-1 overflow-hidden rounded-full bg-muted">
        <If when={level()}>
          {(l) => (
            <View
              class={`h-1 rounded-full transition-all duration-[240ms] ease-in-out motion-reduce:transition-none ${low() ? "bg-destructive" : "bg-primary"}`}
              style={{ width: `${Math.max(l().percent, 2)}%` }}
            />
          )}
        </If>
      </View>
      <Text class="text-xs text-muted-foreground">
        {props.state.kind === "level"
          ? props.state.charging
            ? t("battery.charging")
            : low()
              ? t("battery.low")
              : " "
          : props.state.kind === "loading"
            ? " "
            : props.state.kind === "invalid"
              ? t("battery.invalid")
              : t("battery.notProvided")}
      </Text>
    </View>
  );
}

/** Battery of the slots the model reports (left, right, case; or one battery). */
export function BatteryCard() {
  const battery = reported("battery");
  const slots = () => model()?.batterySlots ?? [];
  const single = () => model()?.singleBattery === true;
  return (
    <Section title={t("battery.title")} testID="battery">
      <View class="flex-row">
        <Each of={slots()} key={(slot) => slot}>
          {(slot) => (
            <>
              <If when={slot() !== slots()[0]}>
                <View class="w-px self-stretch bg-border" />
              </If>
              <Cell
                slot={slot()}
                single={single()}
                state={cellState(battery()?.[slot()], battery() != null || progress() === "loaded")}
              />
            </>
          )}
        </Each>
      </View>
    </Section>
  );
}
