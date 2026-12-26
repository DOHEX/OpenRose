import { cleanup, Clipboard, computed, createMotion, List, signal, Text, View } from "nsh";
import { t } from "nsh/i18n";
import { Icon } from "nsh-icon";
import {
  Activity,
  Check,
  ChevronDown,
  ChevronRight,
  ChevronUp,
  Copy,
  Ellipsis,
  Pause,
  Play,
  ScrollText,
  Search,
  Trash2,
  TriangleAlert,
} from "nsh-icon-lucide";
import type { LogKind, LogLine, LogView, TransportName } from "openrose";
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
  InputClear,
  InputGroup,
  InputGroupAddon,
  InputGroupInput,
  Item,
  ItemActions,
  ItemContent,
  ItemDescription,
  ItemMedia,
  ItemTitle,
  Menu,
  MenuContent,
  MenuItem,
  MenuRadioGroup,
  MenuRadioItem,
  MenuSeparator,
  MenuTrigger,
  Pressable,
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
  Separator,
} from "shadcn-nsh";
import type { Tone } from "shadcn-nsh/theme";
import { colors } from "shadcn-nsh/theme";
import { byteLength, formatHexBytes, formatRowTime, formatWallTime, matchesLogQuery } from "../logFormat";
import { pushDiagnosticsLog, selectTab, showingDevice } from "../nav";
import { logLineText, report } from "../report";
import { clearLog, followLog, logState, model, reconnect, reported, state } from "../rose/store";
import { cardRow, motion, Page, useCopied } from "../ui";

type Filter = "all" | LogKind;
type SortOrder = "newest" | "oldest";

const ALL_KINDS: readonly LogKind[] = ["tx", "rx", "undecoded", "link", "remote", "handoff"];

const kindTone: Record<LogKind, Tone> = {
  tx: "primary",
  rx: "neutral",
  undecoded: "warning",
  remote: "success",
  link: "info",
  handoff: "info",
};

const filter = signal<Filter>("all");
const query = signal("");
const sortOrder = signal<SortOrder>("newest");
const paused = signal(false);
const frozenLog = signal<LogView | null>(null);
const expandedSeq = signal<number | null>(null);
const rowCopied = signal<{ seq: number; kind: "hex" | "line" } | null>(null);
let rowCopiedTimer: ReturnType<typeof setTimeout> | undefined;

const activeLog = computed<LogView>(() => (paused() && frozenLog() ? frozenLog()! : logState()));

const pausedDelta = computed(() =>
  paused() && frozenLog() ? Math.max(0, logState().total - frozenLog()!.total) : 0,
);

const undecodedCount = computed(() => activeLog().lines.filter((l) => l.kind === "undecoded").length);

const visibleLines = computed<readonly LogLine[]>(() => {
  const f = filter();
  const q = query();
  const matched = activeLog().lines.filter((line) => {
    if (f !== "all" && line.kind !== f) return false;
    return matchesLogQuery(line, q, t(`log.${line.kind}`));
  });
  return sortOrder() === "oldest" ? [...matched].reverse() : matched;
});

function countOfKind(kind: LogKind): number {
  let count = 0;
  for (const l of activeLog().lines) {
    if (l.kind === kind) count += 1;
  }
  return count;
}

function togglePause() {
  if (paused()) {
    paused.set(false);
    frozenLog.set(null);
  } else {
    frozenLog.set(logState());
    paused.set(true);
  }
}

function resumeLive() {
  paused.set(false);
  frozenLog.set(null);
}

function resetFilters() {
  filter.set("all");
  query.set("");
}

function handleClearLog() {
  clearLog();
  paused.set(false);
  frozenLog.set(null);
  expandedSeq.set(null);
}

function toggleExpand(seq: number) {
  expandedSeq.update((cur) => (cur === seq ? null : seq));
}

async function copyRowPart(seq: number, kind: "hex" | "line", text: string) {
  await Clipboard.writeText(text);
  rowCopied.set({ seq, kind });
  if (rowCopiedTimer !== undefined) clearTimeout(rowCopiedTimer);
  rowCopiedTimer = setTimeout(() => {
    rowCopied.set(null);
    rowCopiedTimer = undefined;
  }, 2000);
}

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

/** Entry card on Diagnostics overview: summary counts, newest-entry preview, pushes the Log subpage. */
function LogEntryCard() {
  const total = () => logState().total;
  const undecoded = computed(() => logState().lines.filter((l) => l.kind === "undecoded").length);
  const latest = () => logState().lines[0] ?? null;
  const previewText = (line: LogLine) => line.note || formatHexBytes(line.hex);
  return (
    <Card testID="diag-log-card">
      <CardContent>
        <Pressable
          testID="diag-open-log"
          accessibilityLabel={t("diag.logOpen")}
          class="-mx-2 -my-1 rounded-(--radius) px-2 py-1.5"
          onPress={pushDiagnosticsLog}
        >
          <View class="gap-2.5">
            <Item size="sm" style={cardRow} selectable={false}>
              <ItemMedia class="size-6">
                <Icon icon={ScrollText} size={20} class="text-muted-foreground" />
              </ItemMedia>
              <ItemContent>
                <ItemTitle>{t("diag.log")}</ItemTitle>
                <ItemDescription>
                  {total() === 0 ? t("diag.logEmpty") : t("diag.logSummary", { total: total() })}
                </ItemDescription>
              </ItemContent>
              <ItemActions>
                <If when={undecoded() > 0}>
                  <Badge tone="warning" size="sm" testID="diag-log-undecoded">
                    {t("diag.logUndecoded", { count: undecoded() })}
                  </Badge>
                </If>
                <Icon icon={ChevronRight} size={16} class="text-muted-foreground" />
              </ItemActions>
            </Item>
            <If when={latest()}>
              {(line) => (
                <>
                  <Separator />
                  <View class="flex-row items-center gap-2" testID="diag-log-latest">
                    <Badge
                      size="sm"
                      tone={kindTone[line().kind]}
                      variant={line().kind === "handoff" ? "outline" : "default"}
                    >
                      {t(`log.${line().kind}`)}
                    </Badge>
                    <Text
                      class={`min-w-0 flex-1 text-xs text-muted-foreground ${line().note ? "" : "font-mono"}`}
                      style={{ numberOfLines: 1 }}
                    >
                      {previewText(line())}
                    </Text>
                    <Text class="shrink-0 text-xs tabular-nums text-muted-foreground">
                      {formatRowTime(line().atMs, line().wallMs)}
                    </Text>
                  </View>
                </>
              )}
            </If>
          </View>
        </Pressable>
      </CardContent>
    </Card>
  );
}

function ReportCard() {
  const sent = signal<"opened" | "copied" | null>(null);
  return (
    <Card testID="report">
      <CardHeader>
        <CardTitle>{t("diag.report")}</CardTitle>
      </CardHeader>
      <CardContent>
        <Text class="text-sm text-muted-foreground">
          {t(sent() === "opened" ? "report.opened" : sent() === "copied" ? "report.copied" : "diag.reportHint")}
        </Text>
      </CardContent>
      <CardFooter>
        <Button variant="outline" testID="diag-report" onPress={() => void report().then(sent.set)}>
          {t("diag.reportSend")}
        </Button>
      </CardFooter>
    </Card>
  );
}

/** Trailing actions in the Log subpage header: copy filtered lines and overflow menu (sort, clear). */
export function DiagnosticsLogActions() {
  const { copied, mark } = useCopied();
  const copy = async () => {
    const ordered = [...visibleLines()].sort((a, b) => a.seq - b.seq);
    await Clipboard.writeText(ordered.map(logLineText).join("\n"));
    mark();
  };
  return (
    <View class="flex-row items-center gap-1">
      <Button
        size="sm"
        variant="ghost"
        icon={copied() ? Check : Copy}
        disabled={visibleLines().length === 0}
        testID="log-copy"
        onPress={() => void copy()}
      >
        {copied() ? t("log.copied") : t("log.copy")}
      </Button>
      <Menu>
        <MenuTrigger
          icon={Ellipsis}
          size="sm"
          variant="ghost"
          accessibilityLabel={t("log.more")}
          testID="log-menu-button"
        />
        <MenuContent align="end" testID="log-menu">
          <MenuRadioGroup
            label={t("log.sort")}
            value={sortOrder()}
            onValueChange={(value) => sortOrder.set(value as SortOrder)}
          >
            <MenuRadioItem value="newest" testID="log-sort-newest">
              {t("log.sortNewest")}
            </MenuRadioItem>
            <MenuRadioItem value="oldest" testID="log-sort-oldest">
              {t("log.sortOldest")}
            </MenuRadioItem>
          </MenuRadioGroup>
          <MenuSeparator />
          <MenuItem
            destructive
            icon={Trash2}
            disabled={logState().total === 0}
            testID="log-clear"
            onSelect={handleClearLog}
          >
            {t("log.clear")}
          </MenuItem>
        </MenuContent>
      </Menu>
    </View>
  );
}

function LogRowDetail(props: { line: () => LogLine }) {
  const enter = createMotion({ enter: motion.enter.rise });
  const hasHex = () => props.line().hex.length > 0;
  const copiedHex = () => rowCopied()?.seq === props.line().seq && rowCopied()?.kind === "hex";
  const copiedLine = () => rowCopied()?.seq === props.line().seq && rowCopied()?.kind === "line";
  return (
    <View class="items-center px-4 pb-3" testID={`log-detail-${props.line().seq}`}>
      <View
        class="w-full max-w-xl gap-2 rounded-(--radius) bg-muted/40 p-3"
        style={motion.calm() ? undefined : enter.style}
      >
        <View class="flex-row flex-wrap items-center gap-x-3 gap-y-1">
          <Text class="text-xs tabular-nums text-muted-foreground">
            {`${t("log.detailTime")} ${formatWallTime(props.line().wallMs, true)}`}
          </Text>
          <If when={props.line().atMs != null}>
            <Text class="text-xs tabular-nums text-muted-foreground">{`+${props.line().atMs} ms`}</Text>
          </If>
          <If when={hasHex()}>
            <Text class="text-xs tabular-nums text-muted-foreground">
              {t("log.detailBytes", { count: byteLength(props.line().hex) })}
            </Text>
          </If>
        </View>
        <If when={props.line().note}>
          {(note) => <Text class="select-text text-xs text-foreground">{note()}</Text>}
        </If>
        <If when={hasHex()}>
          <Text class="select-text font-mono text-xs text-foreground">{formatHexBytes(props.line().hex)}</Text>
        </If>
        <View class="flex-row items-center gap-2 pt-0.5">
          <If when={hasHex()}>
            <Button
              size="sm"
              variant="outline"
              icon={copiedHex() ? Check : Copy}
              testID={`log-copy-hex-${props.line().seq}`}
              onPress={() => void copyRowPart(props.line().seq, "hex", formatHexBytes(props.line().hex))}
            >
              {copiedHex() ? t("log.copied") : t("log.copyHex")}
            </Button>
          </If>
          <Button
            size="sm"
            variant="outline"
            icon={copiedLine() ? Check : Copy}
            testID={`log-copy-line-${props.line().seq}`}
            onPress={() => void copyRowPart(props.line().seq, "line", logLineText(props.line()))}
          >
            {copiedLine() ? t("log.copied") : t("log.copyLine")}
          </Button>
        </View>
      </View>
    </View>
  );
}

function PausedBanner() {
  const enter = createMotion({ enter: motion.enter.rise });
  return (
    <View
      class="flex-row items-center justify-between gap-2 rounded-(--radius) bg-muted/60 px-3 py-1.5"
      style={motion.calm() ? undefined : enter.style}
      testID="log-paused-banner"
    >
      <Text class="text-xs text-muted-foreground">
        {pausedDelta() > 0 ? t("log.pausedNew", { count: pausedDelta() }) : t("log.pausedNotice")}
      </Text>
      <Button size="sm" variant="ghost" testID="log-resume-banner" onPress={resumeLive}>
        {t("log.resume")}
      </Button>
    </View>
  );
}

function LogRow(props: { line: () => LogLine }) {
  const isExpanded = () => expandedSeq() === props.line().seq;
  const isBoundary = () => props.line().sessionStart === true;
  const hasHex = () => props.line().hex.length > 0;

  return (
    <View
      class={isBoundary() ? "bg-muted/40" : undefined}
      style={{
        borderTopWidth: isBoundary() ? 1 : 0,
        borderTopColor: colors.line,
        borderBottomWidth: 0.5,
        borderBottomColor: colors.line,
      }}
    >
      <Pressable
        testID={`log-${props.line().seq}`}
        accessibilityState={{ expanded: isExpanded() }}
        class="items-center px-4 py-2.5"
        onPress={() => toggleExpand(props.line().seq)}
      >
        <View class="w-full max-w-xl gap-1">
          <View class="flex-row items-center gap-2">
            <Text class="w-16 shrink-0 text-xs tabular-nums text-muted-foreground">
              {formatRowTime(props.line().atMs, props.line().wallMs)}
            </Text>
            <Badge
              size="sm"
              tone={kindTone[props.line().kind]}
              variant={props.line().kind === "handoff" ? "outline" : "default"}
            >
              {t(`log.${props.line().kind}`)}
            </Badge>
            <If when={props.line().note}>
              {(note) => (
                <Text
                  class="min-w-0 flex-1 text-xs font-medium text-foreground"
                  style={isExpanded() ? undefined : { numberOfLines: 1 }}
                >
                  {note()}
                </Text>
              )}
            </If>
            <If when={!props.line().note}>
              <View class="min-w-0 flex-1" />
            </If>
            <Icon
              icon={isExpanded() ? ChevronUp : ChevronDown}
              size={14}
              class="shrink-0 text-muted-foreground"
            />
          </View>
          <If when={hasHex()}>
            <Text
              class="font-mono text-xs text-muted-foreground"
              style={isExpanded() ? undefined : { numberOfLines: 2 }}
            >
              {formatHexBytes(props.line().hex)}
            </Text>
          </If>
        </View>
      </Pressable>
      <If when={isExpanded()}>
        <LogRowDetail line={props.line} />
      </If>
    </View>
  );
}

/** Pushed Log subpage: search, pause, type filter, undecoded shortcut, and expandable virtualized list. */
export function DiagnosticsLog() {
  followLog();
  cleanup(() => {
    paused.set(false);
    frozenLog.set(null);
    expandedSeq.set(null);
    rowCopied.set(null);
    if (rowCopiedTimer !== undefined) {
      clearTimeout(rowCopiedTimer);
      rowCopiedTimer = undefined;
    }
  });
  const isFiltered = () => filter() !== "all" || query().trim() !== "";
  const toggleUndecoded = () => filter.set(filter() === "undecoded" ? "all" : "undecoded");

  return (
    <View class="flex-1" testID="log" style={{ paddingBottom: "env(safe-area-inset-bottom)" }}>
      <View class="items-center px-4 py-3">
        <View class="w-full max-w-xl gap-2">
          <View class="flex-row items-center gap-2">
            <InputGroup size="sm" class="min-w-0 flex-1" testID="log-search-group">
              <InputGroupAddon align="inline-start">
                <Icon icon={Search} size={14} class="text-muted-foreground" />
              </InputGroupAddon>
              <InputGroupInput
                value={query()}
                onValueChange={query.set}
                placeholder={t("log.searchPlaceholder")}
                accessibilityLabel={t("log.searchLabel")}
                testID="log-search"
              />
              <InputGroupAddon align="inline-end">
                <InputClear testID="log-search-clear" />
              </InputGroupAddon>
            </InputGroup>
            <Button
              size="sm"
              variant={paused() ? "default" : "outline"}
              icon={paused() ? Play : Pause}
              testID="log-pause"
              onPress={togglePause}
            >
              {paused() ? t("log.resume") : t("log.pause")}
            </Button>
          </View>
          <View class="flex-row items-center justify-between gap-2">
            <View class="min-w-0 flex-1 flex-row items-center gap-2">
              <Select value={filter()} onValueChange={(value) => value && filter.set(value as Filter)}>
                <SelectTrigger size="sm" class="w-36" testID="log-filter" accessibilityLabel={t("log.filter")}>
                  <SelectValue />
                </SelectTrigger>
                <SelectContent testID="log-filter-menu">
                  <SelectItem value="all">{`${t("log.all")} (${activeLog().lines.length})`}</SelectItem>
                  <Each of={ALL_KINDS}>
                    {(kind) => (
                      <SelectItem value={kind()}>{`${t(`log.${kind()}`)} (${countOfKind(kind())})`}</SelectItem>
                    )}
                  </Each>
                </SelectContent>
              </Select>
              <If when={undecodedCount() > 0}>
                <Button
                  size="sm"
                  variant={filter() === "undecoded" ? "default" : "outline"}
                  icon={TriangleAlert}
                  testID="log-undecoded-pill"
                  onPress={toggleUndecoded}
                >
                  {t("log.undecodedPill", { count: undecodedCount() })}
                </Button>
              </If>
            </View>
            <Text class="shrink-0 text-xs tabular-nums text-muted-foreground" testID="log-count">
              {isFiltered()
                ? t("log.matchedCount", { shown: visibleLines().length, total: activeLog().total })
                : t("log.count", { total: activeLog().total, undecoded: undecodedCount() })}
            </Text>
          </View>
          <If when={paused()}>
            <PausedBanner />
          </If>
        </View>
      </View>
      <If
        when={visibleLines().length > 0}
        else={
          <If
            when={activeLog().total === 0}
            else={
              <Empty testID="log-no-match">
                <EmptyHeader>
                  <EmptyMedia variant="icon">
                    <Icon icon={Search} size={24} class="text-muted-foreground" />
                  </EmptyMedia>
                  <EmptyTitle>{t("log.noMatchTitle")}</EmptyTitle>
                  <EmptyDescription>{t("log.noMatchBody")}</EmptyDescription>
                </EmptyHeader>
                <EmptyContent>
                  <Button variant="outline" testID="log-reset-filter" onPress={resetFilters}>
                    {t("log.resetFilter")}
                  </Button>
                </EmptyContent>
              </Empty>
            }
          >
            <Empty testID="log-empty">
              <EmptyHeader>
                <EmptyMedia variant="icon">
                  <Icon icon={Activity} size={24} class="text-muted-foreground" />
                </EmptyMedia>
                <EmptyTitle>{t("log.emptyTitle")}</EmptyTitle>
                <EmptyDescription>{t("log.emptyBody")}</EmptyDescription>
              </EmptyHeader>
            </Empty>
          </If>
        }
      >
        <List
          each={visibleLines()}
          keyExtractor={(l) => String(l.seq)}
          estimatedItemSize={64}
          class="flex-1"
          style={{ borderTopWidth: 0.5, borderTopColor: colors.line }}
        >
          {(line) => <LogRow line={line} />}
        </List>
      </If>
    </View>
  );
}

/** Diagnostics root: link details (or disconnected guide), log entry card, and problem report. */
export function Diagnostics() {
  followLog();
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
    <Page testID="diagnostics">
      <If
        when={showingDevice()}
        else={
          <Card testID="diagnostics-empty">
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
        }
      >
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
      </If>
      <LogEntryCard />
      <ReportCard />
    </Page>
  );
}
