import { createMotion, effect, signal, untracked, View } from "nsh";
import { t } from "nsh/i18n";
import { Icon } from "nsh-icon";
import { Bluetooth, ChevronDown, ChevronRight, CircleX, Headphones } from "nsh-icon-lucide";
import { BasicComponent, Button, Card, Collapsible, HorizontalDivider, SmallTitle } from "nsh-miuix";
import type { ScanDevice } from "openrose";
import { HandoffCard } from "../components/HandoffCard";
import { PhaseBadge } from "../components/PhaseBadge";
import { UpdateNotice } from "../components/UpdateNotice";
import { openDevice } from "../nav";
import { modelFor } from "../rose/model";
import { connect, progress, scan, scanState, state } from "../rose/store";
import { Alert, Empty, motion, Page, Skeleton, StatusBadge } from "../ui";

function DeviceRow(props: { device: () => ScanDevice; index: () => number }) {
  const entrance = createMotion({ enter: motion.enter.row(props.index()) });
  const d = () => props.device();
  const known = () => modelFor(d().modelKey);
  const current = () => state().address === d().address && progress() !== "idle";
  const details = () =>
    [d().name ?? d().address, d().rssi != null ? `${d().rssi} dBm` : null, t(`list.${d().seenVia}`)]
      .filter(Boolean)
      .join(" · ");
  return (
    <View style={entrance.style}>
      <BasicComponent
        testID={`device-${d().address}`}
        title={known()?.displayName ?? d().name ?? d().address}
        summary={known() ? details() : `${details()} · ${t("list.unidentified")}`}
        disabled={!known()}
        startAction={
          <View class="size-6 items-center justify-center">
            <Icon icon={known() ? Headphones : Bluetooth} size={20} class="text-muted-foreground" />
          </View>
        }
        endAction={
          <If
            when={current()}
            else={
              known() ? (
                <Icon icon={ChevronRight} size={18} class="text-muted-foreground" />
              ) : (
                <StatusBadge variant="outline">{t("list.unidentifiedBadge")}</StatusBadge>
              )
            }
          >
            <PhaseBadge />
          </If>
        }
        onPress={
          known()
            ? async () => {
                if (current() && progress() !== "failed" && progress() !== "lost") return openDevice();
                await connect(d().address);
                if (progress() !== "failed") openDevice();
              }
            : undefined
        }
      />
    </View>
  );
}

/** The device list: scan, what each device identifies as, connect. */
export function DeviceListView() {
  effect(() => {
    untracked(() => {
      if (scanState().scans === 0 && !scanState().scanning) void scan();
    });
  });
  const devices = () => scanState().devices;
  const identified = () => devices().filter((d) => d.modelKey);
  const others = () => devices().filter((d) => !d.modelKey);
  const showOthers = signal(false);
  const scanning = () => scanState().scanning;
  return (
    <Page testID="devices">
      <UpdateNotice />
      <HandoffCard />
      <If when={progress() === "failed"}>
        <Alert
          variant="destructive"
          icon={CircleX}
          title={t("list.connectFailed")}
          description={state().error ?? undefined}
          testID="connect-failed"
        />
      </If>
      <If when={scanState().error}>
        {(e) => (
          <Alert
            variant="destructive"
            icon={CircleX}
            title={t("list.scanFailed")}
            description={e()}
            testID="scan-failed"
          />
        )}
      </If>
      <View class="gap-1">
        <View class="flex-row items-center justify-between gap-2">
          <SmallTitle text={t("list.nearby")} />
          <If when={devices().length > 0 || scanning()}>
            <Button size="sm" variant="default" loading={scanning()} testID="scan" onPress={() => void scan()}>
              {scanning() ? t("list.scanning") : t("list.scan")}
            </Button>
          </If>
        </View>
        <If
          when={identified().length > 0}
          else={
            <If
              when={scanning()}
              else={
                <Card padded>
                  <Empty
                    testID="list-empty"
                    icon={Headphones}
                    title={t("list.emptyTitle")}
                    description={t("list.emptyBody")}
                    action={
                      <Button variant="primary" testID="scan-empty" onPress={() => void scan()}>
                        {t("list.scan")}
                      </Button>
                    }
                  />
                </Card>
              }
            >
              <Card padded testID="list-scanning">
                <View class="gap-3">
                  <Skeleton class="h-10" />
                  <Skeleton class="h-10" />
                  <Skeleton class="h-10" />
                </View>
              </Card>
            </If>
          }
        >
          <Card testID="list">
            <Each of={identified()} key={(d) => d.address}>
              {(device, index) => (
                <>
                  <If when={index() > 0}>
                    <HorizontalDivider />
                  </If>
                  <DeviceRow device={device} index={index} />
                </>
              )}
            </Each>
          </Card>
        </If>
      </View>
      <If when={others().length > 0}>
        <Card testID="others">
          <BasicComponent
            testID="others-toggle"
            accessibilityState={{ expanded: showOthers() }}
            title={t("list.others", { count: others().length })}
            startAction={
              <View class="size-6 items-center justify-center">
                <Icon icon={Bluetooth} size={20} class="text-muted-foreground" />
              </View>
            }
            endAction={
              <Icon icon={showOthers() ? ChevronDown : ChevronRight} size={18} class="text-muted-foreground" />
            }
            onPress={() => showOthers.update((on) => !on)}
          />
          <Collapsible open={showOthers()}>
            <Each of={others()} key={(d) => d.address}>
              {(device, index) => (
                <>
                  <HorizontalDivider />
                  <DeviceRow device={device} index={index} />
                </>
              )}
            </Each>
          </Collapsible>
        </Card>
      </If>
    </Page>
  );
}
