import { Clipboard, computed, List, signal, Text, View } from "nsh";
import { t } from "nsh/i18n";
import { Icon } from "nsh-icon";
import { Activity } from "nsh-icon-lucide";
import type { LogKind, LogLine, TransportName } from "openrose";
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
  Item,
  ItemActions,
  ItemContent,
  ItemTitle,
  Separator,
  Tabs,
  TabsList,
  TabsTrigger,
} from "shadcn-nsh";
import type { Tone } from "shadcn-nsh/theme";
import { colors } from "shadcn-nsh/theme";
import { selectTab, showingDevice } from "../nav";
import { logLineText, report } from "../report";
import { followLog, logState, model, reconnect, reported, state } from "../rose/store";
import { cardRow, bottomBarInset, Page, useCopied } from "../ui";

type View_ = "overview" | "log";
type Filter = "all" | LogKind;

function KeyValueRow(props: { label: string; value: string; selectable?: boolean; tabular?: boolean }) {
  return (
    <Item size="sm" style={cardRow} selectable={false}>
      <ItemContent>
        <ItemTitle>{props.label}</ItemTitle>
      </ItemContent>
      <ItemActions>
        <Text
          class={`text-sm text-muted-foreground ${props.selectable ? "select-text" : ""} ${props.tabular ? "tabular-nums" : ""}`}
        >
          {props.value}
        </Text>
      </ItemActions>
    </Item>
  );
}

function Overview() {
  const firmware = reported("firmware");
  const sent = signal<"opened" | "copied" | null>(null);
  const phaseLabel = () => {
    const phase = state().phase;
    return phase ? t(`diag.phases.${phase}`) : "—";
  };
  const transportLabel = () => {
    const transport = state().transport;
    return transport ? t(`diag.transports.${transport}`) : "—";
  };
  return (
    <Page testID="overview">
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
      <If when={state().transports.length > 0}>
        <Reconnect />
      </If>
      <Card testID="report">
        <CardHeader>
          <CardTitle>{t("diag.report")}</CardTitle>
        </CardHeader>
        <CardContent>
          <Text class="text-sm text-muted-foreground">{t(sent() === "opened" ? "report.opened" : sent() === "copied" ? "report.copied" : "diag.reportHint")}</Text>
        </CardContent>
        <CardFooter>
          <Button variant="outline" testID="diag-report" onPress={() => void report().then(sent.set)}>
            {t("diag.reportSend")}
          </Button>
        </CardFooter>
      </Card>
    </Page>
  );
}

/** Reconnecting over one transport, so that a report can carry how each one went. */
function Reconnect() {
  const busy = signal<TransportName | null>(null);
  const press = async (transport: TransportName) => {
    busy.set(transport);
    try {
      await reconnect(transport);
    } finally {
      busy.set(null);
    }
  };
  return (
    <Card testID="diag-reconnect">
      <CardHeader>
        <CardTitle>{t("diag.reconnect")}</CardTitle>
      </CardHeader>
      <CardContent>
        <Text class="text-sm text-muted-foreground">{t("diag.reconnectHint")}</Text>
      </CardContent>
      <CardFooter class="gap-2">
        <Each of={state().transports}>
          {(transport) => (
            <Button
              variant="outline"
              testID={`diag-reconnect-${transport()}`}
              disabled={busy() !== null}
              onPress={() => void press(transport())}
            >
              {t(`diag.reconnectVia.${transport()}`)}
            </Button>
          )}
        </Each>
      </CardFooter>
    </Card>
  );
}

const kindTone: Record<LogKind, Tone> = {
  tx: "primary",
  rx: "neutral",
  undecoded: "warning",
  remote: "success",
  link: "info",
};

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
  const { copied, mark } = useCopied();
  const copy = async () => {
    await Clipboard.writeText([...lines()].reverse().map(logLineText).join("\n"));
    mark();
  };
  return (
    <View class="flex-1" testID="log" style={{ paddingBottom: bottomBarInset() }}>
      <View class="items-center px-4 py-3">
        <View class="w-full max-w-xl gap-3">
          <Tabs value={filter()} onValueChange={(value) => filter.set(value as Filter)}>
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
                <Icon icon={Activity} size={24} class="text-muted-foreground" />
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
                <Icon icon={Activity} size={24} class="text-muted-foreground" />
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

/** Diagnostics: the link, a problem report with this session's log, and the raw TX/RX log with the undecoded records. */
export function Diagnostics() {
  const view = signal<View_>("overview");
  return (
    <If when={showingDevice()} else={<DiagnosticsEmpty />}>
      <View class="flex-1" testID="diagnostics">
        <View class="items-center px-4 pt-3">
          <View class="w-full max-w-xl">
            <Tabs value={view()} onValueChange={(value) => view.set(value as View_)}>
              <TabsList fill testID="diag-view" accessibilityLabel={t("diag.view")}>
                <TabsTrigger value="overview" class="flex-1">
                  {t("diag.overview")}
                </TabsTrigger>
                <TabsTrigger value="log" class="flex-1">
                  {t("diag.log")}
                </TabsTrigger>
              </TabsList>
            </Tabs>
          </View>
        </View>
        <If when={view() === "overview"} else={<Log />}>
          <Overview />
        </If>
      </View>
    </If>
  );
}
