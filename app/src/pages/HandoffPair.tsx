import { Canvas, cleanup, Clipboard, colorScheme, computed, createMotion, reduceMotion, resource, signal, Text, View } from "nsh";
import { t } from "nsh/i18n";
import { Icon } from "nsh-icon";
import { Check, CircleCheck, CircleX, Copy, RefreshCw, ScanQrCode } from "nsh-icon-lucide";
import { Button, IconButton, TextField } from "nsh-miuix";
import { Scanner } from "nsh-scanner";
import type { HandoffInvite, PeerView } from "openrose";
import { openScanPair } from "../nav";
import { onPairCode } from "../rose/handoff";
import { handoffInvite, handoffPair, state } from "../rose/store";
import { colors } from "../theme";
import { Alert, motion, Page, Section, Skeleton, useCopied } from "../ui";

const CODE_PREFIX = "openrose-pair:";
const QUIET_MODULES = 4;

function QrMatrix(props: { invite: HandoffInvite }) {
  const enter = createMotion({ enter: motion.enter.rise });
  return (
    <View style={enter.style} class="items-center">
      <View
        testID="pair-qr"
        role="image"
        accessibilityLabel={t("handoff.qrLabel")}
        class="size-[224px] overflow-hidden rounded-(--radius-lg) border border-border"
      >
        <Canvas
          class="flex-1"
          draw={(cx, size) => {
            const inv = props.invite;
            const total = inv.size + QUIET_MODULES * 2;
            const side = Math.min(size.width, size.height);
            const cell = side / total;
            const ox = (size.width - side) / 2;
            const oy = (size.height - side) / 2;
            const darkMode = colorScheme() === "dark";
            const light = darkMode ? colors.foreground : colors.card;
            const dark = darkMode ? colors.background : colors.foreground;
            cx.fillStyle = light;
            cx.fillRect(0, 0, size.width, size.height);
            cx.fillStyle = dark;
            for (let r = 0; r < inv.size; r++) {
              const y0 = Math.round(oy + (QUIET_MODULES + r) * cell);
              const y1 = Math.round(oy + (QUIET_MODULES + r + 1) * cell);
              const h = y1 - y0;
              for (let c = 0; c < inv.size; c++) {
                if (!inv.modules[r * inv.size + c]) continue;
                const x0 = Math.round(ox + (QUIET_MODULES + c) * cell);
                const x1 = Math.round(ox + (QUIET_MODULES + c + 1) * cell);
                cx.fillRect(x0, y0, x1 - x0, h);
              }
            }
          }}
        />
      </View>
    </View>
  );
}

function CopyGlyph(props: { copied: boolean }) {
  const swap = createMotion({ enter: motion.enter.swap });
  return (
    <View style={swap.style}>
      <Icon icon={props.copied ? Check : Copy} size={16} class={props.copied ? "text-success" : "text-foreground"} />
    </View>
  );
}

function CopyCodeButton(props: { code: string | null }) {
  const { copied, mark } = useCopied();
  const copy = async () => {
    if (props.code == null) return;
    await Clipboard.writeText(props.code);
    mark();
  };
  return (
    <Button variant="default" disabled={props.code == null} testID="pair-copy" onPress={() => void copy()}>
      <Each of={[copied()]} key={(c) => (c ? "check" : "copy")}>
        {(c) => <CopyGlyph copied={c()} />}
      </Each>
      {copied() ? t("handoff.copied") : t("handoff.copy")}
    </Button>
  );
}

function RemotePairedBanner(props: { peer: PeerView }) {
  const enter = createMotion({ enter: motion.enter.rise });
  return (
    <View style={enter.style} testID="pair-remote-paired" class="flex-row items-start gap-3 py-2">
      <Icon icon={CircleCheck} size={20} class="text-success" />
      <View class="min-w-0 flex-1 gap-1">
        <Text class="text-sm font-medium text-foreground">
          {t("handoff.pairedFromOther", { name: props.peer.name })}
        </Text>
        <Text class="text-xs text-muted-foreground">{t("handoff.pairedFromOtherHint")}</Text>
      </View>
    </View>
  );
}

type PairOutcome = { seq: number; ok: true; name: string } | { seq: number; ok: false };

function PairResultAlert(props: { outcome: PairOutcome }) {
  const enter = createMotion({ enter: motion.enter.rise });
  return (
    <View style={enter.style}>
      <If
        when={props.outcome.ok}
        else={
          <Alert
            variant="destructive"
            icon={CircleX}
            title={t("handoff.pairFailed")}
            description={t("handoff.pairFailedHint")}
            testID="pair-result-error"
          />
        }
      >
        <Alert
          icon={CircleCheck}
          title={t("handoff.pairedWith", { name: props.outcome.ok ? props.outcome.name : "" })}
          testID="pair-result-ok"
        />
      </If>
    </View>
  );
}

/**
 * Add device page: shows this device's single-use pairing QR code (with copy and refresh) and accepts
 * another device's pairing code via paste or camera scan. Switches the code card in place if another device pairs.
 */
export function HandoffPairPage() {
  const invite = resource(async () => {
    const res = await handoffInvite();
    if (!res.invite) throw new Error(res.error);
    return res.invite;
  });
  const shown = computed(() => (invite.loading() ? null : (invite() ?? null)));

  const code = signal("");
  const localError = signal<string | null>(null);
  const fieldShake = createMotion();
  const shaking = signal(false);
  let shakeGen = 0;
  const pairing = signal(false);
  const pairResult = signal<PairOutcome | null>(null);

  const initialPeerIds = new Set((state().handoff?.peers ?? []).map((p) => p.id));
  const pairedLocallyIds = new Set<string>();

  const remotePeer = computed<PeerView | null>(
    () => (state().handoff?.peers ?? []).find((p) => !initialPeerIds.has(p.id) && !pairedLocallyIds.has(p.id)) ?? null,
  );

  let alive = true;
  let resultSeq = 0;

  cleanup(() => {
    alive = false;
  });

  const rejectCode = (message: string) => {
    localError.set(message);
    if (reduceMotion()) return;
    const gen = ++shakeGen;
    shaking.set(true);
    void fieldShake.play("shake").then(() => {
      if (gen === shakeGen) shaking.set(false);
    });
  };

  const clearCodeError = () => {
    if (localError() != null) localError.set(null);
  };

  const pasteCode = async () => {
    clearCodeError();
    try {
      const text = (await Clipboard.readText()).trim();
      if (!alive) return;
      if (!text) {
        rejectCode(t("handoff.clipboardEmpty"));
        return;
      }
      code.set(text);
    } catch {
      if (alive) rejectCode(t("handoff.clipboardEmpty"));
    }
  };

  const submitPair = async () => {
    if (pairing()) return;
    const trimmed = code().trim();
    if (!trimmed.startsWith(CODE_PREFIX) || trimmed.length <= CODE_PREFIX.length) {
      rejectCode(t("handoff.invalidCode"));
      return;
    }
    if (invite()?.code === trimmed) {
      rejectCode(t("handoff.ownCode"));
      return;
    }
    clearCodeError();
    pairResult.set(null);
    pairing.set(true);
    const res = await handoffPair(trimmed);
    if (!alive) return;
    pairing.set(false);
    if (res.peer) {
      pairedLocallyIds.add(res.peer.id);
      code.set("");
      pairResult.set({ seq: ++resultSeq, ok: true, name: res.peer.name });
    } else if (res.error.includes("own pairing code")) {
      rejectCode(t("handoff.ownCode"));
    } else {
      pairResult.set({ seq: ++resultSeq, ok: false });
    }
  };

  const canScan = resource(() => Scanner.available());

  const scanCode = () => {
    if (pairing()) return;
    clearCodeError();
    openScanPair();
  };

  cleanup(
    onPairCode((incoming) => {
      code.set(incoming);
      void submitPair();
    }),
  );

  return (
    <Page testID="pair-page">
      <Section title={t("handoff.myCodeTitle")} testID="pair-invite-card">
        <View class="gap-4">
          <If
            when={remotePeer() == null}
            else={
              <Each of={remotePeer() ? [remotePeer()!] : []} key={(p) => p.id}>
                {(peer) => <RemotePairedBanner peer={peer()} />}
              </Each>
            }
          >
            <If
              when={invite.loading() || invite.error() === undefined}
              else={
                <View class="gap-3">
                  <Alert
                    variant="destructive"
                    icon={CircleX}
                    title={t("handoff.inviteFailed")}
                    testID="pair-invite-error"
                  />
                  <View class="flex-row justify-center">
                    <Button variant="default" testID="pair-refresh" onPress={invite.refetch}>
                      <Icon icon={RefreshCw} size={16} class="text-foreground" />
                      {t("handoff.refreshCode")}
                    </Button>
                  </View>
                </View>
              }
            >
              <If
                when={shown() != null}
                else={
                  <View class="items-center">
                    <Skeleton testID="pair-qr-skeleton" class="size-[224px] rounded-(--radius-lg)" />
                  </View>
                }
              >
                <Each of={shown() ? [shown()!] : []} key={(inv) => inv.code}>
                  {(inv) => <QrMatrix invite={inv()} />}
                </Each>
              </If>
              <Text class="text-center text-xs text-muted-foreground">{t("handoff.myCodeHint")}</Text>
              <View class="flex-row items-center justify-center gap-2">
                <Each of={[shown()?.code ?? null]} key={(c) => c ?? ""}>
                  {(c) => <CopyCodeButton code={c()} />}
                </Each>
                <Button
                  variant="default"
                  loading={invite.loading()}
                  testID="pair-refresh"
                  onPress={invite.refetch}
                >
                  <If when={!invite.loading()}>
                    <Icon icon={RefreshCw} size={16} class="text-foreground" />
                  </If>
                  {t("handoff.refreshCode")}
                </Button>
              </View>
            </If>
          </If>
        </View>
      </Section>

      <Section title={t("handoff.pairOtherTitle")} testID="pair-input-card">
        <View class="gap-3">
          <Text class="text-xs text-muted-foreground">{t("handoff.pairOtherHint")}</Text>
          <View
            class="flex-row items-start gap-2"
            style={shaking() ? { transform: fieldShake.transform } : undefined}
          >
            <View class="min-w-0 flex-1">
              <TextField
                value={code()}
                onChange={({ value }) => {
                  code.set(value);
                  clearCodeError();
                }}
                onSubmit={() => {
                  if (code().trim().length > 0) void submitPair();
                }}
                placeholder={t("handoff.codePlaceholder")}
                accessibilityLabel={t("handoff.codeLabel")}
                error={localError()}
                testID="pair-code-input"
              />
            </View>
            <If when={canScan() === true}>
              <IconButton
                size="md"
                accessibilityLabel={t("handoff.scan")}
                testID="pair-scan"
                onPress={scanCode}
              >
                <Icon icon={ScanQrCode} size={20} class="text-foreground" />
              </IconButton>
            </If>
          </View>
          <View class="flex-row flex-wrap items-center gap-2">
            <Button variant="default" testID="pair-paste" onPress={() => void pasteCode()}>
              {t("handoff.paste")}
            </Button>
            <Button
              variant="primary"
              loading={pairing()}
              disabled={code().trim().length === 0}
              testID="pair-submit"
              onPress={() => void submitPair()}
            >
              {t("handoff.pair")}
            </Button>
          </View>
          <Each of={pairResult() ? [pairResult()!] : []} key={(r) => r.seq}>
            {(outcome) => <PairResultAlert outcome={outcome()} />}
          </Each>
        </View>
      </Section>
    </Page>
  );
}
