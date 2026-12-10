import { Canvas, cleanup, Clipboard, colorScheme, computed, createMotion, effect, platform, reduceMotion, signal, Text, View } from "nsh";
import { t } from "nsh/i18n";
import { Icon } from "nsh-icon";
import { Check, CircleCheck, CircleX, Copy, RefreshCw, ScanQrCode } from "nsh-icon-lucide";
import type { HandoffInvite, PeerView } from "openrose";
import {
  Alert,
  AlertDescription,
  AlertTitle,
  Button,
  Card,
  CardContent,
  CardHeader,
  CardTitle,
  Field,
  FieldError,
  InputGroup,
  InputGroupAddon,
  InputGroupButton,
  InputGroupInput,
  Skeleton,
} from "shadcn-nsh";
import { colors } from "shadcn-nsh/theme";
import { pendingPairCode } from "../rose/handoff";
import { handoffInvite, handoffPair, handoffScanQr, state } from "../rose/store";
import { motion, Page } from "../ui";

const CODE_PREFIX = "openrose-pair:";
const QUIET_MODULES = 4;
const COPIED_MS = 2000;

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
            // QR scanners need dark modules on a light quiet zone in both light and dark appearances.
            const darkMode = colorScheme() === "dark";
            const light = darkMode ? colors.foreground : colors.background;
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
      <Icon icon={props.copied ? Check : Copy} class={props.copied ? "text-success" : "text-foreground"} />
    </View>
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
          <Alert variant="destructive" testID="pair-result-error">
            <Icon icon={CircleX} class="text-destructive" />
            <AlertTitle>{t("handoff.pairFailed")}</AlertTitle>
            <AlertDescription>{t("handoff.pairFailedHint")}</AlertDescription>
          </Alert>
        }
      >
        <Alert testID="pair-result-ok">
          <Icon icon={CircleCheck} class="text-success" />
          <AlertTitle>{t("handoff.pairedWith", { name: props.outcome.ok ? props.outcome.name : "" })}</AlertTitle>
        </Alert>
      </If>
    </View>
  );
}

/**
 * Add device page: shows this device's single-use pairing QR code (with copy and refresh) and accepts
 * another device's pairing code via paste. Switches the code card in place if another device pairs using it.
 */
export function HandoffPairPage() {
  const invite = signal<HandoffInvite | null>(null);
  const loadingInvite = signal(true);
  const inviteFailed = signal(false);
  const copied = signal(false);

  const code = signal("");
  const codeInvalid = signal(false);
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
  let inviteReq = 0;
  let resultSeq = 0;
  let copyTimer: number | undefined;

  cleanup(() => {
    alive = false;
    clearTimeout(copyTimer);
  });

  const clearCopyState = () => {
    clearTimeout(copyTimer);
    copyTimer = undefined;
    copied.set(false);
  };

  const loadInvite = async () => {
    const req = ++inviteReq;
    clearCopyState();
    loadingInvite.set(true);
    inviteFailed.set(false);
    const res = await handoffInvite();
    if (!alive || req !== inviteReq) return;
    loadingInvite.set(false);
    if (res.invite) {
      invite.set(res.invite);
    } else {
      inviteFailed.set(true);
    }
  };

  const copyCode = async () => {
    const current = invite();
    if (!current) return;
    await Clipboard.writeText(current.code);
    if (!alive) return;
    clearCopyState();
    copied.set(true);
    copyTimer = setTimeout(() => {
      if (alive) copied.set(false);
    }, COPIED_MS);
  };

  const rejectCode = (message: string) => {
    codeInvalid.set(true);
    localError.set(message);
    if (reduceMotion()) return;
    const gen = ++shakeGen;
    shaking.set(true);
    void fieldShake.play("shake").then(() => {
      if (gen === shakeGen) shaking.set(false);
    });
  };

  const clearCodeError = () => {
    if (codeInvalid()) codeInvalid.set(false);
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

  const scanning = signal(false);

  const scanCode = async () => {
    if (scanning() || pairing()) return;
    clearCodeError();
    scanning.set(true);
    const res = await handoffScanQr();
    if (!alive) return;
    scanning.set(false);
    if (res.error) {
      rejectCode(res.error.includes("permission") ? t("handoff.cameraDenied") : t("handoff.scanFailed"));
      return;
    }
    if (!res.code) return;
    code.set(res.code.trim());
    void submitPair();
  };

  effect(() => {
    const incoming = pendingPairCode();
    if (!incoming) return;
    pendingPairCode.set(null);
    code.set(incoming);
    void submitPair();
  });

  void loadInvite();

  return (
    <Page testID="pair-page">
      <Card testID="pair-invite-card">
        <CardHeader>
          <CardTitle>{t("handoff.myCodeTitle")}</CardTitle>
        </CardHeader>
        <CardContent class="gap-4">
          <If
            when={remotePeer() == null}
            else={
              <Each of={remotePeer() ? [remotePeer()!] : []} key={(p) => p.id}>
                {(peer) => <RemotePairedBanner peer={peer()} />}
              </Each>
            }
          >
            <If
              when={!inviteFailed()}
              else={
                <View class="gap-3">
                  <Alert variant="destructive" testID="pair-invite-error">
                    <Icon icon={CircleX} class="text-destructive" />
                    <AlertTitle>{t("handoff.inviteFailed")}</AlertTitle>
                  </Alert>
                  <View class="flex-row justify-center">
                    <Button
                      variant="outline"
                      pending={loadingInvite()}
                      testID="pair-refresh"
                      onPress={() => void loadInvite()}
                    >
                      <If when={!loadingInvite()}>
                        <Icon icon={RefreshCw} class="text-foreground" />
                      </If>
                      {t("handoff.refreshCode")}
                    </Button>
                  </View>
                </View>
              }
            >
              <If
                when={invite() != null}
                else={
                  <View class="items-center">
                    <Skeleton testID="pair-qr-skeleton" class="size-[224px] rounded-(--radius-lg)" />
                  </View>
                }
              >
                <Each of={invite() ? [invite()!] : []} key={(inv) => inv.code}>
                  {(inv) => <QrMatrix invite={inv()} />}
                </Each>
              </If>
              <Text class="text-center text-xs text-muted-foreground">{t("handoff.myCodeHint")}</Text>
              <View class="flex-row items-center justify-center gap-2">
                <Button
                  variant="secondary"
                  disabled={invite() == null}
                  testID="pair-copy"
                  onPress={() => void copyCode()}
                >
                  <Each of={[copied()]} key={(c) => (c ? "check" : "copy")}>
                    {(c) => <CopyGlyph copied={c()} />}
                  </Each>
                  {copied() ? t("handoff.copied") : t("handoff.copy")}
                </Button>
                <Button
                  variant="outline"
                  pending={loadingInvite()}
                  testID="pair-refresh"
                  onPress={() => void loadInvite()}
                >
                  <If when={!loadingInvite()}>
                    <Icon icon={RefreshCw} class="text-foreground" />
                  </If>
                  {t("handoff.refreshCode")}
                </Button>
              </View>
            </If>
          </If>
        </CardContent>
      </Card>

      <Card testID="pair-input-card">
        <CardHeader>
          <CardTitle>{t("handoff.pairOtherTitle")}</CardTitle>
        </CardHeader>
        <CardContent class="gap-3">
          <Text class="text-xs text-muted-foreground">{t("handoff.pairOtherHint")}</Text>
          <Field invalid={codeInvalid()}>
            <InputGroup style={shaking() ? { transform: fieldShake.transform } : undefined}>
              <InputGroupInput
                value={code()}
                onChange={({ value }) => {
                  code.set(value);
                  clearCodeError();
                }}
                onSubmit={() => {
                  if (code().trim().length > 0) void submitPair();
                }}
                returnKeyType="done"
                autoCapitalize="none"
                autoCorrect={false}
                placeholder={t("handoff.codePlaceholder")}
                accessibilityLabel={t("handoff.codeLabel")}
                testID="pair-code-input"
              />
              <If when={platform.os === "android"}>
                <InputGroupAddon align="inline-end">
                  <InputGroupButton
                    size="icon-xs"
                    pending={scanning()}
                    accessibilityLabel={t("handoff.scan")}
                    testID="pair-scan"
                    onPress={() => void scanCode()}
                  >
                    <If when={!scanning()}>
                      <Icon icon={ScanQrCode} size={20} class="text-muted-foreground" />
                    </If>
                  </InputGroupButton>
                </InputGroupAddon>
              </If>
            </InputGroup>
            <If when={localError() != null}>
              <FieldError testID="pair-code-error">
                <Text class="text-xs text-destructive">{localError() ?? ""}</Text>
              </FieldError>
            </If>
          </Field>
          <View class="flex-row flex-wrap items-center gap-2">
            <Button variant="secondary" testID="pair-paste" onPress={() => void pasteCode()}>
              {t("handoff.paste")}
            </Button>
            <Button
              variant="default"
              pending={pairing()}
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
        </CardContent>
      </Card>
    </Page>
  );
}
