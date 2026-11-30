import { createMotion, effect, locale, signal, Text, untracked, View } from "nsh";
import { t } from "nsh/i18n";
import type { ScanDevice } from "openrose";
import { chooseLanguage, languages } from "../i18n";
import { PhaseBadge } from "../components/PhaseBadge";
import { go } from "../nav";
import { modelFor } from "../rose/model";
import { connect, progress, scan, scanState, state } from "../rose/store";
import { AppBar, Badge, Button, Empty, Icon, IconButton, Menu, MenuItem, MenuLabel, Notice, Page, Row, Section, Skeleton, motion } from "../ui";

function DeviceRow(props: { device: () => ScanDevice; index: () => number }) {
  const entrance = createMotion({ enter: motion.enter.row(props.index()) });
  const d = () => props.device();
  const known = () => modelFor(d().modelKey);
  const current = () => state().address === d().address && progress() !== "idle";
  const details = () =>
    [d().name ?? d().address, d().rssi != null ? `${d().rssi} dBm` : null, t(`list.${d().seenVia}`)].filter(Boolean).join(" · ");
  return (
    <Row
      testID={`device-${d().address}`}
      style={entrance.style}
      icon={known() ? "headphones" : "bluetooth"}
      title={known()?.displayName ?? d().name ?? d().address}
      description={known() ? details() : `${details()} · ${t("list.unidentified")}`}
      disabled={!known()}
      onPress={
        known()
          ? async () => {
              if (current() && progress() !== "failed" && progress() !== "lost") return go("home");
              await connect(d().address);
              if (progress() !== "failed") go("home");
            }
          : undefined
      }
      trailing={
        <If when={current()} else={known() ? <Icon name="chevron-right" size="sm" tone="muted" /> : <Badge variant="outline">{t("list.unidentifiedBadge")}</Badge>}>
          <PhaseBadge />
        </If>
      }
    />
  );
}

function LanguageMenu() {
  return (
    <Menu trigger={<IconButton icon="languages" accessibilityLabel={t("language.menu")} testID="language-menu" />}>
      <MenuLabel>{t("language.title")}</MenuLabel>
      <Each of={[...languages]} key={(l) => l}>
        {(lang) => (
          <MenuItem
            label={t("language.name", { locale: lang() })}
            checked={locale() === lang()}
            testID={`language-${lang()}`}
            onSelect={() => chooseLanguage(lang())}
          />
        )}
      </Each>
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
          <Notice
            variant="destructive"
            testID="connect-failed"
            title={t("list.connectFailed")}
            description={state().error ?? undefined}
          />
        </If>
        <If when={scanState().error}>
          {(e) => <Notice variant="destructive" testID="scan-failed" title={t("list.scanFailed")} description={e()} />}
        </If>
        <View class="gap-2">
          <View class="flex-row items-center justify-between gap-2 px-1">
            <Text role="header" class="text-sm font-medium text-muted-foreground">
              {t("list.nearby")}
            </Text>
            <If when={devices().length > 0 || scanning()}>
              <Button size="sm" icon="refresh" loading={scanning()} testID="scan" onPress={() => void scan()}>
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
                  <Section>
                    <Empty icon="headphones" title={t("list.emptyTitle")} description={t("list.emptyBody")} testID="list-empty">
                      <Button variant="primary" icon="search" testID="scan-empty" onPress={() => void scan()}>
                        {t("list.scan")}
                      </Button>
                    </Empty>
                  </Section>
                }
              >
                <Section testID="list-scanning">
                  <View class="gap-3 p-4">
                    <Skeleton class="h-10" />
                    <Skeleton class="h-10" />
                    <Skeleton class="h-10" />
                  </View>
                </Section>
              </If>
            }
          >
            <Section testID="list">
              <Each of={identified()} key={(d) => d.address}>
                {(device, index) => <DeviceRow device={device} index={index} />}
              </Each>
            </Section>
          </If>
        </View>
        <If when={others().length > 0}>
          <Section testID="others">
            <Row
              testID="others-toggle"
              icon="bluetooth"
              title={t("list.others", { count: others().length })}
              expanded={showOthers()}
              onPress={() => showOthers.update((on) => !on)}
              trailing={<Icon name={showOthers() ? "chevron-down" : "chevron-right"} size="sm" tone="muted" />}
            />
            <If when={showOthers()}>
              <Each of={others()} key={(d) => d.address}>
                {(device, index) => <DeviceRow device={device} index={index} />}
              </Each>
            </If>
          </Section>
        </If>
      </Page>
    </View>
  );
}
