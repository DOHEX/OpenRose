import { createMotion, effect, signal, untracked, Text, View } from "nsh";
import { t } from "nsh/i18n";
import { Icon } from "nsh-icon";
import { Bluetooth, ChevronDown, ChevronRight, CircleX, Headphones } from "nsh-icon-lucide";
import type { ScanDevice } from "openrose";
import {
  Alert,
  AlertDescription,
  AlertTitle,
  Badge,
  Button,
  Card,
  CardContent,
  Empty,
  EmptyContent,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
  Item,
  ItemActions,
  ItemContent,
  ItemDescription,
  ItemMedia,
  ItemTitle,
  Pressable,
  Separator,
  Skeleton,
} from "shadcn-nsh";
import { HandoffCard } from "../components/HandoffCard";
import { PhaseBadge } from "../components/PhaseBadge";
import { openDevice } from "../nav";
import { modelFor } from "../rose/model";
import { connect, progress, scan, scanState, state } from "../rose/store";
import { cardRow, Page, motion } from "../ui";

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
    <Pressable
      testID={`device-${d().address}`}
      style={entrance.style}
      disabled={!known()}
      class="rounded-(--radius) px-2 py-2.5"
      onPress={
        known()
          ? async () => {
              if (current() && progress() !== "failed" && progress() !== "lost") return openDevice();
              await connect(d().address);
              if (progress() !== "failed") openDevice();
            }
          : undefined
      }
    >
      <Item size="sm" style={cardRow} selectable={false}>
        <ItemMedia class="size-6">
          <Icon icon={known() ? Headphones : Bluetooth} size={20} class="text-muted-foreground" />
        </ItemMedia>
        <ItemContent>
          <ItemTitle>{known()?.displayName ?? d().name ?? d().address}</ItemTitle>
          <ItemDescription>{known() ? details() : `${details()} · ${t("list.unidentified")}`}</ItemDescription>
        </ItemContent>
        <ItemActions>
          <If
            when={current()}
            else={
              known() ? (
                <Icon icon={ChevronRight} class="text-muted-foreground" />
              ) : (
                <Badge variant="outline">{t("list.unidentifiedBadge")}</Badge>
              )
            }
          >
            <PhaseBadge />
          </If>
        </ItemActions>
      </Item>
    </Pressable>
  );
}

/** The device list: scan, what each device identifies as, connect. */
export function DeviceListView() {
  // Look around once when the list first shows and nothing has been scanned yet.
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
      <HandoffCard />
      <If when={progress() === "failed"}>
        <Alert variant="destructive" testID="connect-failed">
          <Icon icon={CircleX} class="text-destructive" />
          <AlertTitle>{t("list.connectFailed")}</AlertTitle>
          <If when={state().error}>{(e) => <AlertDescription>{e()}</AlertDescription>}</If>
        </Alert>
      </If>
      <If when={scanState().error}>
        {(e) => (
          <Alert variant="destructive" testID="scan-failed">
            <Icon icon={CircleX} class="text-destructive" />
            <AlertTitle>{t("list.scanFailed")}</AlertTitle>
            <AlertDescription>{e()}</AlertDescription>
          </Alert>
        )}
      </If>
      <View class="gap-2">
        <View class="flex-row items-center justify-between gap-2 px-1">
          <Text role="header" class="text-sm font-medium text-muted-foreground">
            {t("list.nearby")}
          </Text>
          <If when={devices().length > 0 || scanning()}>
            <Button size="sm" variant="secondary" pending={scanning()} testID="scan" onPress={() => void scan()}>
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
                <Card>
                  <CardContent>
                    <Empty testID="list-empty">
                      <EmptyHeader>
                        <EmptyMedia variant="icon">
                          <Icon icon={Headphones} size={24} class="text-muted-foreground" />
                        </EmptyMedia>
                        <EmptyTitle>{t("list.emptyTitle")}</EmptyTitle>
                        <EmptyDescription>{t("list.emptyBody")}</EmptyDescription>
                      </EmptyHeader>
                      <EmptyContent>
                        <Button variant="default" testID="scan-empty" onPress={() => void scan()}>
                          {t("list.scan")}
                        </Button>
                      </EmptyContent>
                    </Empty>
                  </CardContent>
                </Card>
              }
            >
              <Card testID="list-scanning">
                <CardContent>
                  <View class="gap-3">
                    <Skeleton class="h-10" />
                    <Skeleton class="h-10" />
                    <Skeleton class="h-10" />
                  </View>
                </CardContent>
              </Card>
            </If>
          }
        >
          <Card testID="list">
            <CardContent>
              <Each of={identified()} key={(d) => d.address}>
                {(device, index) => (
                  <>
                    <If when={index() > 0}>
                      <Separator />
                    </If>
                    <DeviceRow device={device} index={index} />
                  </>
                )}
              </Each>
            </CardContent>
          </Card>
        </If>
      </View>
      <If when={others().length > 0}>
        <Card testID="others">
          <CardContent>
            <Pressable
              testID="others-toggle"
              selected={showOthers()}
              class="rounded-(--radius) px-2 py-2.5"
              onPress={() => showOthers.update((on) => !on)}
            >
              <Item size="sm" style={cardRow} selectable={false}>
                <ItemMedia class="size-6">
                  <Icon icon={Bluetooth} size={20} class="text-muted-foreground" />
                </ItemMedia>
                <ItemContent>
                  <ItemTitle>{t("list.others", { count: others().length })}</ItemTitle>
                </ItemContent>
                <ItemActions>
                  <Icon icon={showOthers() ? ChevronDown : ChevronRight} class="text-muted-foreground" />
                </ItemActions>
              </Item>
            </Pressable>
            <If when={showOthers()}>
              <Each of={others()} key={(d) => d.address}>
                {(device, index) => (
                  <>
                    <Separator />
                    <DeviceRow device={device} index={index} />
                  </>
                )}
              </Each>
            </If>
          </CardContent>
        </Card>
      </If>
    </Page>
  );
}
