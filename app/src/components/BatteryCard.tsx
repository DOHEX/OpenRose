import { Text, View } from "nsh";
import { t } from "nsh/i18n";
import { Icon } from "nsh-icon";
import { BatteryCharging } from "nsh-icon-lucide";
import type { BatterySlotName, CellView } from "openrose";
import { Card, CardContent, CardHeader, CardTitle, Progress, Separator, Skeleton } from "shadcn-nsh";
import { useSource } from "../rose/source";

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

/** One battery slot: a number, a progress bar, and the reason when there is no number. 0% and "unavailable" never look alike. */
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
            <Icon icon={BatteryCharging} class="text-success" />
          </If>
        </View>
      </If>
      <Progress
        value={level() ? Math.max(level()!.percent, 2) : 0}
        height={6}
        tone={level() ? (low() ? "destructive" : "primary") : "neutral"}
      />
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
  const src = useSource();
  const battery = src.reported("battery");
  const slots = () => src.model()?.batterySlots ?? [];
  const single = () => src.model()?.singleBattery === true;
  return (
    <Card testID="battery">
      <CardHeader>
        <CardTitle>{t("battery.title")}</CardTitle>
      </CardHeader>
      <CardContent>
        <View class="flex-row gap-3">
          <Each of={slots()} key={(slot) => slot}>
            {(slot) => (
              <>
                <If when={slot() !== slots()[0]}>
                  <Separator orientation="vertical" />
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
      </CardContent>
    </Card>
  );
}
