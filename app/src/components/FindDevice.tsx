import { createMotion, LayoutAnimation, signal, Text, View } from "nsh";
import { t } from "nsh/i18n";
import { Button, Card, HorizontalDivider, Icon } from "nsh-miuix";
import type { CellView, FindTargetName } from "openrose";
import { offers } from "../rose/model";
import { useSource } from "../rose/source";
import { confirm, motion, Section, StatusBadge } from "../ui";
import { Setting } from "./Setting";
import { WriteStatus } from "./WriteStatus";

type RingTarget = Exclude<FindTargetName, "stop">;
type Side = "left" | "right";

const RIPPLE_DELAYS = [0, 700, 1400] as const;

function confirmTitleFor(target: RingTarget, single: boolean): string {
  if (single) return t("find.confirmTitle");
  if (target === "left") return t("find.confirmLeft");
  if (target === "right") return t("find.confirmRight");
  return t("find.confirmBoth");
}

function ringingLabelFor(left: boolean, right: boolean, single: boolean): string {
  if (single) return t("find.ringing");
  if (left && right) return t("find.ringingBoth");
  if (left) return t("find.ringingLeft");
  return t("find.ringingRight");
}

function earMetaText(ringing: boolean, cell: CellView | null | undefined): string {
  if (ringing) return t("find.ringing");
  if (cell?.inCase === true) {
    return cell.percent != null
      ? t("find.inCasePercent", { percent: cell.percent })
      : t("find.inCase");
  }
  if (cell?.percent != null) return t("find.batteryPercent", { percent: cell.percent });
  return t("find.tapToRing");
}

function SwappingGlyph(props: { icon: string; pixelSize: number; active: boolean }) {
  const swap = createMotion({ enter: motion.enter.swap });
  return (
    <View style={motion.calm() ? undefined : swap.style}>
      <Icon
        name={props.icon}
        pixelSize={props.pixelSize}
        class={props.active ? "text-primary" : "text-muted-foreground"}
      />
    </View>
  );
}

function RippleRing(props: { delay: number }) {
  const wave = createMotion({ enter: motion.ripple(props.delay) });
  return (
    <View
      accessibilityElementsHidden
      style={wave.style}
      class="pointer-events-none absolute inset-0 rounded-full border-2 border-primary bg-primary/10"
    />
  );
}

function AcousticNode(props: { active: boolean; idleIcon: string }) {
  return (
    <View class="flex-1 items-center justify-center">
      <View class="relative size-36 items-center justify-center">
        <View
          accessibilityElementsHidden
          class={`pointer-events-none absolute inset-2 rounded-full border ${props.active ? "border-primary/20" : "border-border/45"}`}
        />
        <View
          accessibilityElementsHidden
          class={`pointer-events-none absolute inset-6 rounded-full border ${props.active ? "border-primary/35 bg-primary/5" : "border-border/75"}`}
        />
        <If when={props.active && !motion.calm()}>
          <Each of={RIPPLE_DELAYS} key={(d) => d}>
            {(delay) => <RippleRing delay={delay()} />}
          </Each>
        </If>
        <View
          class={`size-16 items-center justify-center rounded-full border ${props.active ? "border-primary bg-accent" : "border-border bg-muted"}`}
        >
          <If
            when={props.active}
            else={<SwappingGlyph icon={props.idleIcon} pixelSize={28} active={false} />}
          >
            <SwappingGlyph icon="SoundWave" pixelSize={28} active />
          </If>
        </View>
      </View>
    </View>
  );
}

function StatusHeadline(props: { ringing: boolean; label: string; hint: string }) {
  const enter = createMotion({ enter: motion.enter.rise });
  return (
    <View style={motion.calm() ? undefined : enter.style} class="items-center gap-1.5">
      <If
        when={props.ringing}
        else={<Text class="text-sm font-medium text-foreground">{props.label}</Text>}
      >
        <StatusBadge tone="primary" testID="ringing">
          {props.label}
        </StatusBadge>
      </If>
      <Text class="text-center text-xs text-muted-foreground">{props.hint}</Text>
    </View>
  );
}

function EarCard(props: {
  side: Side;
  ringing: boolean;
  cell: CellView | null | undefined;
  disabled: boolean;
  loading?: boolean;
  onRing: () => void;
}) {
  const badge = () => (props.side === "left" ? "L" : "R");
  const title = () => t(`find.${props.side}`);
  const meta = () => earMetaText(props.ringing, props.cell);
  const label = () => (props.side === "left" ? t("find.ringLeftLabel") : t("find.ringRightLabel"));
  return (
    <Card padded class="min-w-0 flex-1">
      <View class="gap-3">
        <View class="flex-row items-center gap-2.5">
          <View
            class={`size-8 shrink-0 items-center justify-center rounded-full ${props.ringing ? "bg-primary" : "bg-muted"}`}
          >
            <Text
              class={`text-xs font-semibold ${props.ringing ? "text-primary-foreground" : "text-foreground"}`}
            >
              {badge()}
            </Text>
          </View>
          <View class="min-w-0 flex-1 gap-0.5">
            <Text class="text-sm font-medium text-foreground">{title()}</Text>
            <Text
              class={`text-xs tabular-nums ${props.ringing ? "font-medium text-primary" : "text-muted-foreground"}`}
            >
              {meta()}
            </Text>
          </View>
          <If when={props.ringing}>
            <Icon name="SoundWave" pixelSize={18} class="shrink-0 text-primary" />
          </If>
        </View>
        <Button
          size="sm"
          variant="default"
          class="w-full"
          loading={props.loading}
          disabled={props.disabled}
          testID={`find-${props.side}`}
          accessibilityLabel={label()}
          onPress={props.onRing}
        >
          {props.ringing ? t("find.ringAgain") : t("find.ringEar")}
        </Button>
      </View>
    </Card>
  );
}

export interface FindSectionProps {
  /** Compact inline card for surfaces that share space with other controls (e.g. remote device). */
  compact?: boolean;
}

/**
 * Find device: acoustic stage and spatial channel controls on the dedicated find page, or a compact card inline on the
 * remote device page. Always asks before ringing because the tone is loud, and keeps Stop reachable for models whose
 * protocol never reports ringing status.
 */
export function FindSection(props: FindSectionProps) {
  const src = useSource();
  const m = src.model;
  const rings = () => (m()?.findTargets ?? []).filter((target): target is RingTarget => target !== "stop");
  const left = src.reported("findLeft");
  const right = src.reported("findRight");
  const battery = src.reported("battery");
  const isTws = () => rings().includes("left") && rings().includes("right");
  const hasBoth = () => rings().includes("both");
  const single = () => rings().length === 1;
  const leftOn = () => left() === true;
  const rightOn = () => right() === true;
  const ringing = () => leftOn() || rightOn();
  const pendingTarget = signal<FindTargetName | null>(null);
  const busy = (target: FindTargetName) => src.isPending("findDevice") && pendingTarget() === target;

  const sendFind = (target: FindTargetName) => {
    LayoutAnimation.easeInEaseOut();
    pendingTarget.set(target);
    void src.write({ kind: "findDevice", target }).finally(() => {
      if (pendingTarget() === target) pendingTarget.set(null);
    });
  };

  const ring = async (target: RingTarget) => {
    const ok = await confirm({
      title: confirmTitleFor(target, single()),
      description: src.remote
        ? `${t("find.confirmBody")}${t("find.confirmRemote", { holder: src.holder() ?? "" })}`
        : t("find.confirmBody"),
      confirmLabel: t("find.ring"),
      cancelLabel: t("cancel"),
    });
    if (ok) sendFind(target);
  };

  const stop = () => sendFind("stop");

  const targetActive = (target: RingTarget) =>
    target === "left" ? leftOn() : target === "right" ? rightOn() : leftOn() && rightOn();

  const statusLabel = () =>
    ringing() ? ringingLabelFor(leftOn(), rightOn(), single()) : t("find.ready");

  const statusHint = () =>
    ringing() ? t("find.ringingHint") : isTws() ? t("find.readyTws") : t("find.hint");

  const stageKey = () => `${ringing() ? "on" : "off"}-${leftOn() ? "L" : ""}${rightOn() ? "R" : ""}`;

  const singleCaption = () => {
    const cell = battery()?.case ?? battery()?.left ?? battery()?.right;
    if (cell?.percent != null) return t("find.batteryPercent", { percent: cell.percent });
    return "";
  };

  const singleTarget = (): RingTarget => rings()[0] ?? "left";

  return (
    <If when={offers(m(), "findDevice")}>
      <If
        when={!props.compact}
        else={
          <Section title={t("find.title")} testID="find">
            <Setting
              cap="findDevice"
              icon="FindDevice"
              title={t("find.device")}
              description={ringing() ? statusHint() : t("find.hint")}
              trailing={
                <If when={ringing()}>
                  <StatusBadge tone="primary" testID="ringing">
                    {ringingLabelFor(leftOn(), rightOn(), single())}
                  </StatusBadge>
                </If>
              }
            >
              <View class="flex-row flex-wrap gap-2">
                <Each of={rings()} key={(target) => target}>
                  {(target) => (
                    <Button
                      size="sm"
                      variant={targetActive(target()) ? "primary" : "default"}
                      disabled={!src.canWrite()}
                      testID={`find-${target()}`}
                      onPress={() => void ring(target())}
                    >
                      {single() ? t("find.ring") : t(`find.${target()}`)}
                    </Button>
                  )}
                </Each>
                <Button
                  size="sm"
                  variant={ringing() ? "destructive" : "default"}
                  disabled={!src.canWrite()}
                  testID="find-stop"
                  onPress={stop}
                >
                  {t("find.stop")}
                </Button>
              </View>
            </Setting>
          </Section>
        }
      >
        <View class="gap-3">
          <Card testID="find" class="overflow-hidden">
            <View class="h-40 w-full flex-row items-center pt-2">
              <If
                when={isTws()}
                else={
                  <AcousticNode
                    active={ringing()}
                    idleIcon={m()?.earType === "head" ? "BluetoothHeadphones" : "Earphones"}
                  />
                }
              >
                <AcousticNode active={leftOn()} idleIcon="Earphones" />
                <AcousticNode active={rightOn()} idleIcon="Earphones" />
              </If>
            </View>
            <View class="pb-4">
              <If
                when={isTws()}
                else={
                  <View class="items-center gap-0.5 px-4">
                    <Text class="text-sm font-medium text-foreground">
                      {m()?.displayName ?? t("find.device")}
                    </Text>
                    <If when={singleCaption() !== ""}>
                      <Text class="text-xs tabular-nums text-muted-foreground">{singleCaption()}</Text>
                    </If>
                  </View>
                }
              >
                <View class="w-full flex-row">
                  <View class="flex-1 items-center">
                    <Text class={`text-sm font-medium ${leftOn() ? "text-primary" : "text-foreground"}`}>
                      {t("find.left")}
                    </Text>
                  </View>
                  <View class="flex-1 items-center">
                    <Text class={`text-sm font-medium ${rightOn() ? "text-primary" : "text-foreground"}`}>
                      {t("find.right")}
                    </Text>
                  </View>
                </View>
              </If>
            </View>
            <HorizontalDivider />
            <View class="items-center px-4 py-3.5">
              <Each of={[stageKey()]} key={(k) => k}>
                {() => <StatusHeadline ringing={ringing()} label={statusLabel()} hint={statusHint()} />}
              </Each>
            </View>
          </Card>

          <If when={isTws()}>
            <View class="flex-row gap-3">
              <EarCard
                side="left"
                ringing={leftOn()}
                cell={battery()?.left}
                disabled={!src.canWrite()}
                loading={busy("left")}
                onRing={() => void ring("left")}
              />
              <EarCard
                side="right"
                ringing={rightOn()}
                cell={battery()?.right}
                disabled={!src.canWrite()}
                loading={busy("right")}
                onRing={() => void ring("right")}
              />
            </View>
          </If>

          <View class="gap-2.5">
            <If
              when={ringing()}
              else={
                <>
                  <If when={isTws() && hasBoth()}>
                    <Button
                      variant="primary"
                      size="lg"
                      class="w-full"
                      loading={busy("both")}
                      disabled={!src.canWrite()}
                      testID="find-both"
                      onPress={() => void ring("both")}
                    >
                      {t("find.ringBoth")}
                    </Button>
                  </If>
                  <If when={single()}>
                    <Button
                      variant="primary"
                      size="lg"
                      class="w-full"
                      loading={busy(singleTarget())}
                      disabled={!src.canWrite()}
                      testID={`find-${singleTarget()}`}
                      onPress={() => void ring(singleTarget())}
                    >
                      {t("find.ring")}
                    </Button>
                  </If>
                  <Button
                    variant="default"
                    size="md"
                    class="w-full"
                    loading={busy("stop")}
                    disabled={!src.canWrite()}
                    testID="find-stop"
                    onPress={stop}
                  >
                    {t("find.stop")}
                  </Button>
                </>
              }
            >
              <Button
                variant="destructive"
                size="lg"
                class="w-full"
                loading={busy("stop")}
                disabled={!src.canWrite()}
                testID="find-stop"
                onPress={stop}
              >
                {t("find.stop")}
              </Button>
              <If when={isTws() && hasBoth() && !(leftOn() && rightOn())}>
                <Button
                  variant="default"
                  size="md"
                  class="w-full"
                  loading={busy("both")}
                  disabled={!src.canWrite()}
                  testID="find-both"
                  onPress={() => void ring("both")}
                >
                  {t("find.ringBoth")}
                </Button>
              </If>
              <If when={single()}>
                <Button
                  variant="default"
                  size="md"
                  class="w-full"
                  loading={busy(singleTarget())}
                  disabled={!src.canWrite()}
                  testID={`find-${singleTarget()}`}
                  onPress={() => void ring(singleTarget())}
                >
                  {t("find.ringAgain")}
                </Button>
              </If>
            </If>
            <WriteStatus cap="findDevice" inset={false} />
          </View>

          <View class="flex-row items-center gap-2 px-1 pt-0.5">
            <Icon name="HearingAid" pixelSize={16} class="shrink-0 text-muted-foreground" />
            <Text class="flex-1 text-xs text-muted-foreground">{t("find.safetyNote")}</Text>
          </View>
        </View>
      </If>
    </If>
  );
}
