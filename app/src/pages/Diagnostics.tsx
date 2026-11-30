import { Clipboard, computed, List, signal, Text, View } from "nsh";
import { t } from "nsh/i18n";
import type { LogKind, LogLine, ValidationLevel } from "openrose";
import { named } from "../i18n";
import { followLog, logState, model, reported, state } from "../rose/store";
import { Badge, Button, Empty, Page, Row, Section, Segmented, type BadgeVariant } from "../ui";

const levelVariant: Record<ValidationLevel, BadgeVariant> = {
  static: "outline",
  read: "neutral",
  written: "primary",
  confirmed: "success",
};

type View_ = "validation" | "log";
type Filter = "all" | LogKind;

function Validation() {
  const firmware = reported("firmware");
  return (
    <Page testID="validation">
      <Section title={t("diag.link")}>
        <Row title={t("diag.address")} trailing={<Text class="select-text text-sm text-muted-foreground">{state().address ?? "—"}</Text>} />
        <Row title={t("diag.phase")} trailing={<Text class="text-sm text-muted-foreground">{state().phase ? t(`diag.phases.${state().phase}`) : "—"}</Text>} />
        <Row title={t("diag.firmware")} trailing={<Text class="text-sm tabular-nums text-muted-foreground">{firmware()?.display ?? "—"}</Text>} />
        <Row title={t("diag.model")} trailing={<Text class="text-sm text-muted-foreground">{model()?.internalName ?? "—"}</Text>} />
      </Section>
      <Section title={t("diag.levels")} footer={t("diag.levelsFooter")} testID="levels-list">
        <Each of={model()?.validation ?? []} key={(v) => v.capability}>
          {(v) => (
            <Row
              testID={`level-${v().capability}`}
              title={named("cap", v().capability)}
              trailing={<Badge variant={levelVariant[v().level]}>{t(`level.${v().level}`)}</Badge>}
            />
          )}
        </Each>
      </Section>
    </Page>
  );
}

const kindVariant: Record<LogKind, BadgeVariant> = { tx: "primary", rx: "neutral", undecoded: "warning" };

function LogRow(props: { line: () => LogLine }) {
  return (
    <View class="items-center border-b border-border px-4 py-2" testID={`log-${props.line().seq}`}>
      <View class="w-full max-w-xl gap-0.5">
        <View class="flex-row items-center gap-2">
          <Text class="w-20 text-xs tabular-nums text-muted-foreground">{`+${props.line().atMs} ms`}</Text>
          <Badge variant={kindVariant[props.line().kind]}>{t(`log.${props.line().kind}`)}</Badge>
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
    const text = [...lines()].reverse().map((l) => `+${l.atMs}ms ${l.kind} ${l.hex}${l.note ? ` # ${l.note}` : ""}`).join("\n");
    await Clipboard.writeText(text);
    copied.set(true);
    setTimeout(() => copied.set(false), 2000);
  };
  return (
    <View class="flex-1" testID="log">
      <View class="items-center px-4 py-3">
        <View class="w-full max-w-xl gap-3">
          <Segmented<Filter>
            items={[
              { value: "all", label: t("log.all") },
              { value: "tx", label: t("log.tx") },
              { value: "rx", label: t("log.rx") },
              { value: "undecoded", label: t("log.undecodedFilter") },
            ]}
            value={filter()}
            accessibilityLabel={t("log.filter")}
            testID="log-filter"
            onChange={(value) => filter.set(value)}
          />
          <View class="flex-row items-center justify-between gap-2">
            <Text class="text-xs text-muted-foreground" testID="log-count">
              {t("log.count", { total: logState().total, undecoded: undecoded() })}
            </Text>
            <Button size="sm" variant="outline" icon={copied() ? "check" : "copy"} disabled={lines().length === 0} testID="log-copy" onPress={copy}>
              {copied() ? t("log.copied") : t("log.copy")}
            </Button>
          </View>
        </View>
      </View>
      <If when={lines().length > 0} else={<Empty icon="activity" title={t("log.emptyTitle")} description={t("log.emptyBody")} testID="log-empty" />}>
        <List each={lines()} keyExtractor={(l) => String(l.seq)} estimatedItemSize={56} class="flex-1 border-t border-border">
          {(line) => <LogRow line={line} />}
        </List>
      </If>
    </View>
  );
}

/** Diagnostics: verification level per capability, and the raw TX/RX log with the undecoded records. */
export function Diagnostics() {
  const view = signal<View_>("validation");
  return (
    <View class="flex-1" testID="diagnostics">
      <View class="items-center px-4 pt-3">
        <View class="w-full max-w-xl">
          <Segmented<View_>
            items={[
              { value: "validation", label: t("diag.levels") },
              { value: "log", label: t("diag.log") },
            ]}
            value={view()}
            accessibilityLabel={t("diag.view")}
            testID="diag-view"
            onChange={(value) => view.set(value)}
          />
        </View>
      </View>
      <If when={view() === "validation"} else={<Log />}>
        <Validation />
      </If>
    </View>
  );
}
