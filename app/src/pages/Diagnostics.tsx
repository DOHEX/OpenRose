import { writeFile } from "fs/promises";
import { cleanup, Clipboard, computed, createMotion, List, resource, signal, Text, View } from "nsh";
import { FileDialog, isAvailable as isDesktopAvailable } from "nsh/desktop";
import { t } from "nsh/i18n";
import { Share } from "nsh-extra";
import {
  ArrowPreference,
  BasicComponent,
  Button,
  Card,
  Collapsible,
  DropdownMenu,
  DropdownMenuItem,
  DropdownMenuSeparator,
  FloatingActionButton,
  HorizontalDivider,
  Icon,
  IconButton,
  SearchBar,
  ThemeScope,
  Tooltip,
} from "nsh-miuix";
import type { LogKind, LogLine, LogView, TransportName } from "openrose";
import { byteLength, formatHexBytes, formatRowTime, formatWallTime, matchesLogQuery } from "../lib/logFormat";
import { pushDiagnosticsLog, selectTab, showingDevice } from "../app/nav";
import { logLineText, report } from "../state/report";
import { clearLog, followLog, logState, model, reconnect, reported, state } from "../rose/store";
import { colors, type Tone } from "../app/theme";
import {
  Empty,
  motion,
  Page,
  safeLeadingInset,
  safeTrailingInset,
  Section,
  ShellLayoutContext,
  StatusBadge,
  useCopied,
} from "../ui";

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

function toggleSortOrder() {
  sortOrder.update((cur) => (cur === "newest" ? "oldest" : "newest"));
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
    <BasicComponent
      interactive={false}
      title={props.label}
      endAction={
        <Text
          class={`text-sm text-muted-foreground ${props.selectable ? "select-text" : ""} ${props.tabular ? "tabular-nums" : ""}`}
        >
          {props.value}
        </Text>
      }
    />
  );
}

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
    <Section title={t("diag.reconnect")} testID="diag-reconnect" padded>
      <View class="gap-3">
        <Text class="text-sm text-muted-foreground">{t("diag.reconnectHint")}</Text>
        <View class="flex-row flex-wrap gap-2">
          <Each of={state().transports}>
            {(transport) => (
              <Button
                size="sm"
                testID={`diag-reconnect-${transport()}`}
                loading={busy() === transport()}
                disabled={busy() !== null}
                onPress={() => void press(transport())}
              >
                {t(`diag.reconnectVia.${transport()}`)}
              </Button>
            )}
          </Each>
        </View>
      </View>
    </Section>
  );
}

function LogEntryCard() {
  const total = () => logState().total;
  const undecoded = computed(() => logState().lines.filter((l) => l.kind === "undecoded").length);
  const latest = () => logState().lines[0] ?? null;
  const previewText = (line: LogLine) => line.note || formatHexBytes(line.hex);
  return (
    <Card testID="diag-log-card">
      <ArrowPreference
        testID="diag-open-log"
        accessibilityLabel={t("diag.logOpen")}
        title={t("diag.log")}
        summary={total() === 0 ? t("diag.logEmpty") : t("diag.logSummary", { total: total() })}
        endText={undecoded() > 0 ? t("diag.logUndecoded", { count: undecoded() }) : undefined}
        startAction={
          <View class="size-6 items-center justify-center">
            <Icon name="DocumentSummary" pixelSize={20} class="text-muted-foreground" />
          </View>
        }
        onPress={pushDiagnosticsLog}
      />
      <If when={latest()}>
        {(line) => (
          <>
            <HorizontalDivider />
            <View class="flex-row items-center gap-2 px-4 py-3" testID="diag-log-latest">
              <StatusBadge
                size="sm"
                tone={kindTone[line().kind]}
                variant={line().kind === "handoff" ? "outline" : "default"}
              >
                {t(`log.${line().kind}`)}
              </StatusBadge>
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
    </Card>
  );
}

function ReportCard() {
  const sent = signal<"opened" | "copied" | null>(null);
  return (
    <Section title={t("diag.report")} testID="report" padded>
      <View class="gap-3">
        <Text class="text-sm text-muted-foreground">
          {t(sent() === "opened" ? "report.opened" : sent() === "copied" ? "report.copied" : "diag.reportHint")}
        </Text>
        <View class="flex-row">
          <Button size="sm" testID="diag-report" onPress={() => void report().then(sent.set)}>
            {t("diag.reportSend")}
          </Button>
        </View>
      </View>
    </Section>
  );
}

const SHARE_MAX_CHARS = 256 * 1024;

function defaultLogFileName(): string {
  const raw = model()?.displayName ?? state().modelKey ?? "openrose";
  const safe = raw.replace(/[^a-zA-Z0-9._-]+/g, "-").replace(/^-+|-+$/g, "");
  return `openrose-${safe || "session"}-log.txt`;
}

function chronologicalLines(entries: readonly LogLine[]): LogLine[] {
  return [...entries].sort((a, b) => a.seq - b.seq);
}

function shareableLog(entries: readonly LogLine[]): string {
  const newestFirst = [...entries].sort((a, b) => b.seq - a.seq);
  const kept: string[] = [];
  let total = 0;
  for (const entry of newestFirst) {
    const text = logLineText(entry);
    const next = total + text.length + (kept.length > 0 ? 1 : 0);
    if (next > SHARE_MAX_CHARS) break;
    kept.push(text);
    total = next;
  }
  return kept.reverse().join("\n");
}

/**
 * Trailing actions in the Log subpage header: wide desktop panes show export, copy, and clear directly; mobile and
 * narrow desktop panes (`<500pt` content width) keep copy one tap away and group export/share and destructive clear
 * into a `⋯` overflow menu so the compact header title always has clear breathing room.
 */
export function DiagnosticsLogActions() {
  const { copied, mark } = useCopied();
  const exported = useCopied();
  const exportFailed = useCopied();
  const shareReady = resource(() => (isDesktopAvailable ? Promise.resolve(false) : Share.available().catch(() => false)));
  const copy = async () => {
    await Clipboard.writeText(chronologicalLines(visibleLines()).map(logLineText).join("\n"));
    mark();
  };
  const exportLog = async () => {
    const content = chronologicalLines(visibleLines()).map(logLineText).join("\n");
    if (!content) return;
    try {
      const path = await FileDialog.saveFile({
        fileName: defaultLogFileName(),
        filters: [{ name: t("log.fileType"), extensions: ["txt", "log"] }],
      });
      if (!path) return;
      await writeFile(path, content);
      exported.mark();
    } catch {
      exportFailed.mark();
    }
  };
  const shareLog = async () => {
    const text = shareableLog(visibleLines());
    if (!text) return;
    try {
      await Share.show({ title: defaultLogFileName(), text });
    } catch {
      return;
    }
  };
  const shell = ShellLayoutContext();
  const iconSize = isDesktopAvailable ? "sm" : "md";
  const compactActions = () => !isDesktopAvailable || shell.paneWidth() < 500;
  const exportLabel = () =>
    exported.copied() ? t("log.exported") : exportFailed.copied() ? t("log.exportFailed") : t("log.export");
  const copyLabel = () => (copied() ? t("log.copied") : t("log.copy"));
  const canShareInMenu = () => !isDesktopAvailable && shareReady() === true;
  return (
    <View class="flex-row items-center gap-1">
      <If
        when={compactActions()}
        else={
          <>
            <Tooltip
              trigger={
                <IconButton
                  icon={exported.copied() ? "Ok" : "Download"}
                  size="sm"
                  disabled={visibleLines().length === 0}
                  accessibilityLabel={exportLabel()}
                  testID="log-export"
                  onPress={() => void exportLog()}
                />
              }
            >
              {exportLabel()}
            </Tooltip>
            <Tooltip
              trigger={
                <IconButton
                  icon={copied() ? "Ok" : "Copy"}
                  size="sm"
                  disabled={visibleLines().length === 0}
                  accessibilityLabel={copyLabel()}
                  testID="log-copy"
                  onPress={() => void copy()}
                />
              }
            >
              {copyLabel()}
            </Tooltip>
            <Tooltip
              trigger={
                <IconButton
                  icon="Delete"
                  size="sm"
                  disabled={logState().total === 0}
                  accessibilityLabel={t("log.clear")}
                  testID="log-clear"
                  onPress={handleClearLog}
                />
              }
            >
              {t("log.clear")}
            </Tooltip>
          </>
        }
      >
        <Tooltip
          trigger={
            <IconButton
              icon={copied() ? "Ok" : "Copy"}
              size={iconSize}
              disabled={visibleLines().length === 0}
              accessibilityLabel={copyLabel()}
              testID="log-copy"
              onPress={() => void copy()}
            />
          }
        >
          {copyLabel()}
        </Tooltip>
        <DropdownMenu
          align="end"
          anchorIcon="More"
          trigger={
            <IconButton
              icon="More"
              size={iconSize}
              accessibilityLabel={t("log.more")}
              testID="log-more"
            />
          }
        >
          <If when={isDesktopAvailable}>
            <DropdownMenuItem
              icon={exported.copied() ? "Ok" : "Download"}
              disabled={visibleLines().length === 0}
              testID="log-export"
              onSelect={() => void exportLog()}
            >
              {exportLabel()}
            </DropdownMenuItem>
            <DropdownMenuSeparator />
          </If>
          <If when={canShareInMenu()}>
            <DropdownMenuItem
              icon="Share"
              disabled={visibleLines().length === 0}
              testID="log-share"
              onSelect={() => void shareLog()}
            >
              {t("log.share")}
            </DropdownMenuItem>
            <DropdownMenuSeparator />
          </If>
          <DropdownMenuItem
            icon="Delete"
            destructive
            disabled={logState().total === 0}
            testID="log-clear"
            onSelect={handleClearLog}
          >
            {t("log.clear")}
          </DropdownMenuItem>
        </DropdownMenu>
      </If>
    </View>
  );
}

function LogRowDetail(props: { line: () => LogLine }) {
  const hasHex = () => props.line().hex.length > 0;
  const copiedHex = () => rowCopied()?.seq === props.line().seq && rowCopied()?.kind === "hex";
  const copiedLine = () => rowCopied()?.seq === props.line().seq && rowCopied()?.kind === "line";
  return (
    <View class="gap-2 px-4 py-3" testID={`log-detail-${props.line().seq}`}>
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
            testID={`log-copy-hex-${props.line().seq}`}
            onPress={() => void copyRowPart(props.line().seq, "hex", formatHexBytes(props.line().hex))}
          >
            <Icon name={copiedHex() ? "Ok" : "Copy"} pixelSize={14} class="text-foreground" />
            {copiedHex() ? t("log.copied") : t("log.copyHex")}
          </Button>
        </If>
        <Button
          size="sm"
          testID={`log-copy-line-${props.line().seq}`}
          onPress={() => void copyRowPart(props.line().seq, "line", logLineText(props.line()))}
        >
          <Icon name={copiedLine() ? "Ok" : "Copy"} pixelSize={14} class="text-foreground" />
          {copiedLine() ? t("log.copied") : t("log.copyLine")}
        </Button>
      </View>
    </View>
  );
}

function PausedBanner() {
  const enter = createMotion({ enter: motion.enter.rise });
  return (
    <View
      class="flex-row items-center justify-between gap-2 rounded-(--radius-md) bg-muted px-3 py-1.5"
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
    <View class="items-center px-3 pb-2">
      <Card class="w-full max-w-xl">
        <Card
          variant="default"
          showIndication
          role="button"
          focusable
          accessibilityState={{ expanded: isExpanded() }}
          testID={`log-${props.line().seq}`}
          class="w-full"
          style={{ borderRadius: 0 }}
          onPress={() => expandedSeq.set(isExpanded() ? null : props.line().seq)}
        >
          <View class="relative w-full flex-row items-center gap-2 px-4 py-3">
            <If when={isBoundary()}>
              <View
                testID={`log-session-start-${props.line().seq}`}
                class="pointer-events-none absolute inset-y-2.5 left-1.5 w-1 rounded-full bg-primary"
              />
            </If>
            <View class="min-w-0 flex-1 gap-1 pr-2">
              <View class="flex-row items-center gap-2">
                <Text class="w-16 shrink-0 text-right text-xs tabular-nums text-muted-foreground">
                  {formatRowTime(props.line().atMs, props.line().wallMs)}
                </Text>
                <StatusBadge
                  size="sm"
                  tone={kindTone[props.line().kind]}
                  variant={props.line().kind === "handoff" ? "outline" : "default"}
                >
                  {t(`log.${props.line().kind}`)}
                </StatusBadge>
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
            <Icon name={isExpanded() ? "PageUp" : "PageDown"} pixelSize={16} class="shrink-0 text-muted-foreground" />
          </View>
        </Card>
        <Collapsible open={isExpanded()}>
          <HorizontalDivider />
          <LogRowDetail line={props.line} />
        </Collapsible>
      </Card>
    </View>
  );
}

const LOG_FAB_SIZE = 56;
const LOG_FAB_SIDE_MARGIN = 12;
const LOG_FAB_BOTTOM_MARGIN = 16;
const LOG_FAB_CLEARANCE = LOG_FAB_SIZE + LOG_FAB_BOTTOM_MARGIN * 2;

/** Pushed Log subpage: search, pause, type filter, undecoded shortcut, and expandable virtualized list. */
export function DiagnosticsLog() {
  followLog();
  const shell = ShellLayoutContext();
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
  const filterItems = (): { value: Filter; title: string }[] => [
    { value: "all", title: `${t("log.all")} (${activeLog().lines.length})` },
    ...ALL_KINDS.map((kind) => ({ value: kind, title: `${t(`log.${kind}`)} (${countOfKind(kind)})` })),
  ];
  const currentFilterLabel = () =>
    filterItems().find((item) => item.value === filter())?.title ?? t("log.all");

  const body = (
    <View
      class="flex-1"
      testID={isDesktopAvailable ? "log" : undefined}
      style={{
        paddingBottom: isDesktopAvailable ? "env(safe-area-inset-bottom)" : undefined,
        paddingLeft: safeLeadingInset(shell.railInset()),
        paddingRight: safeTrailingInset(),
      }}
    >
      <View class="items-center px-3 py-3">
        <View class="w-full max-w-xl gap-2">
          <View class="w-full" testID="log-search-group">
            <SearchBar
              value={query()}
              expanded={false}
              placeholder={t("log.searchPlaceholder")}
              testID="log-search"
              onChange={({ value }) => query.set(value)}
            />
          </View>
          <View class="flex-row flex-wrap items-center justify-between gap-2">
            <View class="flex-row flex-wrap items-center gap-2">
              <DropdownMenu
                trigger={
                  <Button
                    size="sm"
                    accessibilityLabel={t("log.filter")}
                    testID="log-filter"
                  >
                    {currentFilterLabel()}
                    <Icon name="ChevronsUpDown" size="xs" />
                  </Button>
                }
              >
                <Each of={filterItems()} key={(item) => item.value}>
                  {(item) => (
                    <DropdownMenuItem
                      checked={filter() === item().value}
                      onSelect={() => filter.set(item().value)}
                    >
                      {item().title}
                    </DropdownMenuItem>
                  )}
                </Each>
              </DropdownMenu>
              <Button
                size="sm"
                accessibilityLabel={`${t("log.sort")}: ${sortOrder() === "newest" ? t("log.sortNewest") : t("log.sortOldest")}`}
                testID="log-sort"
                onPress={toggleSortOrder}
              >
                <Icon
                  name={sortOrder() === "newest" ? "Sort1" : "Sort2"}
                  pixelSize={14}
                  class="text-foreground"
                />
                {sortOrder() === "newest" ? t("log.sortNewest") : t("log.sortOldest")}
              </Button>
              <If when={isDesktopAvailable}>
                <Button
                  size="sm"
                  variant={paused() ? "primary" : "default"}
                  testID="log-pause"
                  onPress={togglePause}
                >
                  <Icon
                    name={paused() ? "Play" : "Pause"}
                    pixelSize={14}
                    class={paused() ? "text-primary-foreground" : "text-foreground"}
                  />
                  {paused() ? t("log.resume") : t("log.pause")}
                </Button>
              </If>
              <If when={undecodedCount() > 0}>
                <Button
                  size="sm"
                  variant={filter() === "undecoded" ? "primary" : "default"}
                  testID="log-undecoded-pill"
                  onPress={toggleUndecoded}
                >
                  <Icon
                    name="Error1"
                    pixelSize={14}
                    class={filter() === "undecoded" ? "text-primary-foreground" : "text-warning"}
                  />
                  {t("log.undecodedPill", { count: undecodedCount() })}
                </Button>
              </If>
            </View>
            <If when={isFiltered()}>
              <Text class="shrink-0 text-xs tabular-nums text-muted-foreground" testID="log-count">
                {t("log.matchedCount", { shown: visibleLines().length, total: activeLog().total })}
              </Text>
            </If>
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
              <Empty
                testID="log-no-match"
                icon="Search"
                title={t("log.noMatchTitle")}
                description={t("log.noMatchBody")}
                action={
                  <Button testID="log-reset-filter" onPress={resetFilters}>
                    {t("log.resetFilter")}
                  </Button>
                }
              />
            }
          >
            <Empty testID="log-empty" icon="Activity" title={t("log.emptyTitle")} description={t("log.emptyBody")} />
          </If>
        }
      >
        <List
          each={visibleLines()}
          keyExtractor={(l) => String(l.seq)}
          estimatedItemSize={72}
          class="flex-1"
          footer={
            isDesktopAvailable ? undefined : (
              <View style={{ paddingBottom: `calc(env(safe-area-inset-bottom) + ${LOG_FAB_CLEARANCE}px)` }} />
            )
          }
        >
          {(line) => <LogRow line={line} />}
        </List>
      </If>
    </View>
  );

  if (isDesktopAvailable) return body;

  const fabSize = `${LOG_FAB_SIZE}px`;
  return (
    <View testID="log" class="relative flex-1">
      {body}
      <View
        class="absolute inset-0 items-end justify-end"
        style={{
          pointerEvents: "box-none",
          paddingRight: safeTrailingInset(LOG_FAB_SIDE_MARGIN),
          paddingBottom: `calc(env(safe-area-inset-bottom) + ${LOG_FAB_BOTTOM_MARGIN}px)`,
        }}
      >
        <View style={{ pointerEvents: "auto" }}>
          <ThemeScope
            tokens={
              paused()
                ? { "fab-size": fabSize }
                : {
                    "fab-size": fabSize,
                    "fab-background": colors.card,
                    "fab-foreground": colors.foreground,
                  }
            }
          >
            <FloatingActionButton
              testID="log-pause"
              icon={paused() ? "Play" : "Pause"}
              glass={!paused()}
              hidden={activeLog().total === 0 && !paused()}
              accessibilityLabel={paused() ? t("log.resume") : t("log.pause")}
              onPress={togglePause}
            />
          </ThemeScope>
        </View>
      </View>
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
          <Card padded testID="diagnostics-empty">
            <Empty
              icon="Activity"
              title={t("diag.emptyTitle")}
              description={t("diag.emptyBody")}
              action={
                <Button variant="primary" testID="diag-go-device" onPress={() => selectTab("device")}>
                  {t("diag.goDevice")}
                </Button>
              }
            />
          </Card>
        }
      >
        <Section title={t("diag.link")}>
          <KeyValueRow label={t("diag.address")} value={state().address ?? "—"} selectable />
          <HorizontalDivider />
          <KeyValueRow label={t("diag.transport")} value={transportLabel()} />
          <HorizontalDivider />
          <KeyValueRow label={t("diag.phase")} value={phaseLabel()} />
          <HorizontalDivider />
          <KeyValueRow label={t("diag.firmware")} value={firmware()?.display ?? "—"} tabular />
          <HorizontalDivider />
          <KeyValueRow label={t("diag.model")} value={model()?.internalName ?? "—"} />
        </Section>
        <If when={state().transports.length > 0}>
          <Reconnect />
        </If>
      </If>
      <LogEntryCard />
      <ReportCard />
    </Page>
  );
}
