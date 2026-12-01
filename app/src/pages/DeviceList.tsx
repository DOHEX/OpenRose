import { createMotion, effect, locale, signal, Text, untracked, View } from "nsh";
import { t } from "nsh/i18n";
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
  IconButton,
  Menu,
  MenuCheckboxItem,
  MenuContent,
  MenuLabel,
  MenuTrigger,
  Pressable,
  Separator,
  Skeleton,
} from "shadcn-nsh";
import { PhaseBadge } from "../components/PhaseBadge";
import { chooseLanguage, languages } from "../i18n";
import { go } from "../nav";
import { modelFor } from "../rose/model";
import { connect, progress, scan, scanState, state } from "../rose/store";
import { AppBar, AppIcon, Page, motion } from "../ui";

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
              if (current() && progress() !== "failed" && progress() !== "lost") return go("home");
              await connect(d().address);
              if (progress() !== "failed") go("home");
            }
          : undefined
      }
    >
      <View class="flex-row items-center gap-3">
        <View class="size-6 items-center justify-center">
          <AppIcon name={known() ? "headphones" : "bluetooth"} size="md" tone="muted" />
        </View>
        <View class="min-w-0 flex-1 gap-0.5">
          <Text class="text-sm font-medium text-foreground">{known()?.displayName ?? d().name ?? d().address}</Text>
          <Text class="text-xs text-muted-foreground">
            {known() ? details() : `${details()} · ${t("list.unidentified")}`}
          </Text>
        </View>
        <If
          when={current()}
          else={
            known() ? (
              <AppIcon name="chevron-right" size="sm" tone="muted" />
            ) : (
              <Badge variant="outline">{t("list.unidentifiedBadge")}</Badge>
            )
          }
        >
          <PhaseBadge />
        </If>
      </View>
    </Pressable>
  );
}

function LanguageMenu() {
  return (
    <Menu>
      <MenuTrigger>
        <IconButton variant="ghost" accessibilityLabel={t("language.menu")} testID="language-menu">
          <AppIcon name="languages" size="md" />
        </IconButton>
      </MenuTrigger>
      <MenuContent align="end">
        <MenuLabel>{t("language.title")}</MenuLabel>
        <Each of={[...languages]} key={(l) => l}>
          {(lang) => (
            <MenuCheckboxItem
              checked={locale() === lang()}
              testID={`language-${lang()}`}
              onSelect={() => chooseLanguage(lang())}
            >
              {t("language.name", { locale: lang() })}
            </MenuCheckboxItem>
          )}
        </Each>
      </MenuContent>
    </Menu>
  );
}

/** The device list: scan, what each device identifies as, connect. */
export function DeviceList() {
  // Look around once when the list first shows and nothing has been scanned yet.
  effect(() => {
    untracked(() => {
      if (scanState().scans === 0 && !scanState().scanning && progress() === "idle") void scan();
    });
  });
  const devices = () => scanState().devices;
  const identified = () => devices().filter((d) => d.modelKey);
  const others = () => devices().filter((d) => !d.modelKey);
  const showOthers = signal(false);
  const scanning = () => scanState().scanning;
  return (
    <View class="flex-1" testID="devices">
      <AppBar title={t("app.name")} trailing={<LanguageMenu />} />
      <Page>
        <If when={progress() === "failed"}>
          <Alert variant="destructive" testID="connect-failed">
            <AppIcon name="circle-x" size="sm" tone="destructive" />
            <AlertTitle>{t("list.connectFailed")}</AlertTitle>
            <If when={state().error}>{(e) => <AlertDescription>{e()}</AlertDescription>}</If>
          </Alert>
        </If>
        <If when={scanState().error}>
          {(e) => (
            <Alert variant="destructive" testID="scan-failed">
              <AppIcon name="circle-x" size="sm" tone="destructive" />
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
              <Button size="sm" variant="secondary" busy={scanning()} testID="scan" onPress={() => void scan()}>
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
                            <AppIcon name="headphones" size="lg" tone="muted" />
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
                <View class="flex-row items-center gap-3">
                  <View class="size-6 items-center justify-center">
                    <AppIcon name="bluetooth" size="md" tone="muted" />
                  </View>
                  <Text class="min-w-0 flex-1 text-sm font-medium text-foreground">
                    {t("list.others", { count: others().length })}
                  </Text>
                  <AppIcon name={showOthers() ? "chevron-down" : "chevron-right"} size="sm" tone="muted" />
                </View>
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
    </View>
  );
}
