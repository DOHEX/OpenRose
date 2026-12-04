import { Clipboard, computed, List, signal, Text, View } from "nsh";
import { t } from "nsh/i18n";
import type { LogKind, LogLine, ValidationLevel } from "openrose";
import {
  Badge,
  Button,
  Card,
  CardContent,
  CardFooter,
  CardHeader,
  CardTitle,
  Empty,
  EmptyContent,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
  Separator,
  Tabs,
  TabsList,
  TabsTrigger,
  type BadgeVariant,
} from "shadcn-nsh";
import type { Tone } from "shadcn-nsh/theme";
import { colors } from "shadcn-nsh/theme";
import { named } from "../i18n";
import { selectTab, showingDevice } from "../nav";
import { followLog, logState, model, reported, state } from "../rose/store";
import { AppIcon, bottomBarInset, Page } from "../ui";

const levelStyle: Record<ValidationLevel, { variant: BadgeVariant; tone: Tone }> = {
  static: { variant: "outline", tone: "neutral" },
  read: { variant: "default", tone: "neutral" },
  written: { variant: "default", tone: "accent" },
  confirmed: { variant: "default", tone: "success" },
};

type View_ = "validation" | "log";
type Filter = "all" | LogKind;

function KeyValueRow(props: { label: string; value: string; selectable?: boolean; tabular?: boolean }) {
  return (
    <View class="flex-row items-center justify-between gap-3">
      <Text class="text-sm text-foreground">{props.label}</Text>
      <Text
        class={`text-sm text-muted-foreground ${props.selectable ? "select-text" : ""} ${props.tabular ? "tabular-nums" : ""}`}
      >
        {props.value}
      </Text>
    </View>
  );
}

function Validation() {
  const firmware = reported("firmware");
  const phaseLabel = () => {
    const phase = state().phase;
    return phase ? t(`diag.phases.${phase}`) : "—";
  };
  const transportLabel = () => {
    const transport = state().transport;
    return transport ? t(`diag.transports.${transport}`) : "—";
  };
  return (
    <Page testID="validation">
      <Card>
        <CardHeader>
          <CardTitle>{t("diag.link")}</CardTitle>
        </CardHeader>
        <CardContent>
          <KeyValueRow label={t("diag.address")} value={state().address ?? "—"} selectable />
          <Separator />
          <KeyValueRow label={t("diag.transport")} value={transportLabel()} />
          <Separator />
          <KeyValueRow label={t("diag.phase")} value={phaseLabel()} />
          <Separator />
          <KeyValueRow label={t("diag.firmware")} value={firmware()?.display ?? "—"} tabular />
          <Separator />
          <KeyValueRow label={t("diag.model")} value={model()?.internalName ?? "—"} />
        </CardContent>
      </Card>
      <Card testID="levels-list">
        <CardHeader>
          <CardTitle>{t("diag.levels")}</CardTitle>
        </CardHeader>
        <CardContent>
          <Each of={model()?.validation ?? []} key={(v) => v.capability}>
            {(v, index) => (
              <>
                <If when={index() > 0}>
                  <Separator />
                </If>
                <View class="flex-row items-center justify-between gap-3" testID={`level-${v().capability}`}>
                  <Text class="min-w-0 flex-1 text-sm text-foreground">{named("cap", v().capability)}</Text>
                  <Badge variant={levelStyle[v().level].variant} tone={levelStyle[v().level].tone}>
                    {t(`level.${v().level}`)}
                  </Badge>
                </View>
              </>
            )}
          </Each>
        </CardContent>
        <CardFooter>
          <Text class="text-xs text-muted-foreground">{t("diag.levelsFooter")}</Text>
        </CardFooter>
      </Card>
    </Page>
  );
}

const kindTone: Record<LogKind, Tone> = { tx: "accent", rx: "neutral", undecoded: "warning" };

function LogRow(props: { line: () => LogLine }) {
  return (
    <View
      class="items-center px-4 py-2"
      style={{ borderBottomWidth: 0.5, borderBottomColor: colors.line }}
      testID={`log-${props.line().seq}`}
    >
      <View class="w-full max-w-xl gap-0.5">
        <View class="flex-row items-center gap-2">
          <Text class="w-20 text-xs tabular-nums text-muted-foreground">{`+${props.line().atMs} ms`}</Text>
          <Badge tone={kindTone[props.line().kind]}>{t(`log.${props.line().kind}`)}</Badge>
        </View>
        <Text class="select-text font-mono text-xs text-foreground">{props.line().hex || "—"}</Text>
        <If when={props.line().note}>{(n) => <Text class="text-xs text-muted-foreground">{n()}</Text>}</If>
      </View>
    </View>
  );
}

function Log() {
  followLog();
  const filter = signal<Filter>("all");
  const lines = computed(() => logState().lines.filter((l) => filter() === "all" || l.kind === filter()));
  const undecoded = computed(() => logState().lines.filter((l) => l.kind === "undecoded").length);
  const copied = signal(false);
  const copy = async () => {
    const text = [...lines()]
      .reverse()
      .map((l) => `+${l.atMs}ms ${l.kind} ${l.hex}${l.note ? ` # ${l.note}` : ""}`)
      .join("\n");
    await Clipboard.writeText(text);
    copied.set(true);
    setTimeout(() => copied.set(false), 2000);
  };
  return (
    <View class="flex-1" testID="log" style={{ paddingBottom: bottomBarInset() }}>
      <View class="items-center px-4 py-3">
        <View class="w-full max-w-xl gap-3">
          <Tabs value={filter()} onChange={({ value }) => filter.set(value as Filter)}>
            <TabsList fill testID="log-filter" accessibilityLabel={t("log.filter")}>
              <TabsTrigger value="all" class="flex-1">
                {t("log.all")}
              </TabsTrigger>
              <TabsTrigger value="tx" class="flex-1">
                {t("log.tx")}
              </TabsTrigger>
              <TabsTrigger value="rx" class="flex-1">
                {t("log.rx")}
              </TabsTrigger>
              <TabsTrigger value="undecoded" class="flex-1">
                {t("log.undecodedFilter")}
              </TabsTrigger>
            </TabsList>
          </Tabs>
          <View class="flex-row items-center justify-between gap-2">
            <Text class="text-xs text-muted-foreground" testID="log-count">
              {t("log.count", { total: logState().total, undecoded: undecoded() })}
            </Text>
            <Button size="sm" variant="outline" disabled={lines().length === 0} testID="log-copy" onPress={copy}>
              {copied() ? t("log.copied") : t("log.copy")}
            </Button>
          </View>
        </View>
      </View>
      <If
        when={lines().length > 0}
        else={
          <Empty testID="log-empty">
            <EmptyHeader>
              <EmptyMedia variant="icon">
                <AppIcon name="activity" size="lg" tone="muted" />
              </EmptyMedia>
              <EmptyTitle>{t("log.emptyTitle")}</EmptyTitle>
              <EmptyDescription>{t("log.emptyBody")}</EmptyDescription>
            </EmptyHeader>
          </Empty>
        }
      >
        <List
          each={lines()}
          keyExtractor={(l) => String(l.seq)}
          estimatedItemSize={56}
          class="flex-1"
          style={{ borderTopWidth: 0.5, borderTopColor: colors.line }}
        >
          {(line) => <LogRow line={line} />}
        </List>
      </If>
    </View>
  );
}

function DiagnosticsEmpty() {
  return (
    <Page testID="diagnostics-empty">
      <Card>
        <CardContent>
          <Empty>
            <EmptyHeader>
              <EmptyMedia variant="icon">
                <AppIcon name="activity" size="lg" tone="muted" />
              </EmptyMedia>
              <EmptyTitle>{t("diag.emptyTitle")}</EmptyTitle>
              <EmptyDescription>{t("diag.emptyBody")}</EmptyDescription>
            </EmptyHeader>
            <EmptyContent>
              <Button variant="default" testID="diag-go-device" onPress={() => selectTab("device")}>
                {t("diag.goDevice")}
              </Button>
            </EmptyContent>
          </Empty>
        </CardContent>
      </Card>
    </Page>
  );
}

/** Diagnostics: verification level per capability, and the raw TX/RX log with the undecoded records. */
export function Diagnostics() {
  const view = signal<View_>("validation");
  return (
    <If when={showingDevice()} else={<DiagnosticsEmpty />}>
      <View class="flex-1" testID="diagnostics">
        <View class="items-center px-4 pt-3">
          <View class="w-full max-w-xl">
            <Tabs value={view()} onChange={({ value }) => view.set(value as View_)}>
              <TabsList fill testID="diag-view" accessibilityLabel={t("diag.view")}>
                <TabsTrigger value="validation" class="flex-1">
                  {t("diag.levels")}
                </TabsTrigger>
                <TabsTrigger value="log" class="flex-1">
                  {t("diag.log")}
                </TabsTrigger>
              </TabsList>
            </Tabs>
          </View>
        </View>
        <If when={view() === "validation"} else={<Log />}>
          <Validation />
        </If>
      </View>
    </If>
  );
}
