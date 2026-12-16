import { cleanup, createMotion, signal, Text, View } from "nsh";
import { t } from "nsh/i18n";
import { Haptics, isAvailable as isMobileAvailable } from "nsh/mobile";
import * as scanner from "nsh-scanner";
import type { DetectedBarcode } from "nsh-scanner";
import { Button } from "shadcn-nsh";
import { motion } from "../ui";

const CODE_PREFIX = "openrose-pair:";
const LOCK_HOLD_MS = 420;
const WRONG_CODE_MS = 2400;
const HIGHLIGHT_PAD = 8;

type Problem = "denied" | "busy" | "failed";

const isPairCode = (code: DetectedBarcode) => {
  const value = code.rawValue.trim();
  return value.startsWith(CODE_PREFIX) && value.length > CODE_PREFIX.length;
};

/**
 * The camera over the whole page, reading QR codes in the square guide. A pairing code holds the frame, outlines the
 * code where the held frame shows it, and after a beat hands the code to `onCode`; any other QR code only says so and
 * scanning goes on. Camera errors show in place of the hint, with a way back.
 */
export function ScanPairPage(props: { onCode: (code: string) => void; onClose: () => void }) {
  const held = signal(false);
  const ready = signal(false);
  const problem = signal<Problem | null>(null);
  const wrongCode = signal(false);
  const locked = signal<DetectedBarcode | null>(null);
  let pending: string | null = null;
  let timer: number | undefined;
  let wrongTimer: number | undefined;
  cleanup(() => {
    clearTimeout(timer);
    clearTimeout(wrongTimer);
  });

  const finish = (code: string) => {
    timer = setTimeout(() => props.onCode(code), LOCK_HOLD_MS);
  };

  const onScan = (event: { codes: DetectedBarcode[] }) => {
    if (held()) return;
    const hit = event.codes.find(isPairCode);
    if (!hit) {
      wrongCode.set(true);
      clearTimeout(wrongTimer);
      wrongTimer = setTimeout(() => wrongCode.set(false), WRONG_CODE_MS);
      return;
    }
    wrongCode.set(false);
    pending = hit.rawValue.trim();
    held.set(true);
    if (isMobileAvailable) Haptics.notification("success");
  };

  const onPaused = (event: { codes: DetectedBarcode[] }) => {
    if (pending == null) return;
    const shown = event.codes.find((code) => code.rawValue.trim() === pending);
    locked.set(shown ?? null);
    finish(pending);
  };

  const onPausedLayout = (event: { codes: DetectedBarcode[] }) => {
    if (pending == null) return;
    locked.set(event.codes.find((code) => code.rawValue.trim() === pending) ?? null);
  };

  const onError = (event: { code: string }) => {
    ready.set(false);
    problem.set(event.code === "EACCES" ? "denied" : event.code === "EBUSY" ? "busy" : "failed");
  };

  const hint = () => {
    switch (problem()) {
      case "denied":
        return t("handoff.cameraDenied");
      case "busy":
        return t("handoff.cameraBusy");
      case "failed":
        return t("handoff.scanFailed");
      default:
        return wrongCode() ? t("handoff.notPairCode") : t("handoff.scanHint");
    }
  };

  return (
    <View testID="scan-page" class="flex-1 bg-black">
      <scanner.ScannerView
        testID="scan-camera"
        class="absolute inset-0 items-center justify-center pb-[calc(env(safe-area-inset-bottom)+96px)] pl-[env(safe-area-inset-left)] pr-[env(safe-area-inset-right)] pt-6"
        paused={held()}
        accessibilityLabel={t("handoff.scanCamera")}
        onReady={() => {
          problem.set(null);
          ready.set(true);
        }}
        onScan={onScan}
        onPaused={onPaused}
        onPausedLayout={onPausedLayout}
        onError={onError}
      >
        <Guide ready={ready()} locked={held()} />
        <If when={locked()}>{(code) => <LockedCode code={code()} />}</If>
      </scanner.ScannerView>
      <View
        class="absolute inset-x-0 bottom-0 items-center gap-3 px-8 pb-[calc(env(safe-area-inset-bottom)+32px)]"
        accessibilityLiveRegion="polite"
      >
        <Text
          testID={problem() ? "scan-problem" : wrongCode() ? "scan-wrong-code" : "scan-hint"}
          class="text-center text-sm text-white/90"
        >
          {hint()}
        </Text>
        <If when={problem() != null}>
          <Button variant="secondary" testID="scan-close" onPress={props.onClose}>
            {t("back")}
          </Button>
        </If>
      </View>
    </View>
  );
}

/**
 * The part read: a rounded square with the scrim outside it and four corner guides, which come in once the camera's
 * picture shows and step aside while a code is locked.
 */
function Guide(props: { ready: boolean; locked: boolean }) {
  return (
    <scanner.ScanArea
      class="pointer-events-none aspect-square w-[68%] max-w-[300px]"
      maskClass={props.ready ? "bg-black/60" : "bg-black"}
    >
      <If when={props.ready && !props.locked}>
        <Corners />
      </If>
    </scanner.ScanArea>
  );
}

function Corners() {
  const frame = createMotion({ enter: motion.enter.swap });
  const corner = (x: number, y: number) => createMotion({ enter: motion.breathe(x, y) }).style;
  return (
    <View class="absolute inset-0" style={frame.style} accessibilityElementsHidden>
      <View
        class="absolute left-0 top-0 size-8 rounded-tl-(--radius-lg) border-l-4 border-t-4 border-white"
        style={corner(1, 1)}
      />
      <View
        class="absolute right-0 top-0 size-8 rounded-tr-(--radius-lg) border-r-4 border-t-4 border-white"
        style={corner(-1, 1)}
      />
      <View
        class="absolute bottom-0 left-0 size-8 rounded-bl-(--radius-lg) border-b-4 border-l-4 border-white"
        style={corner(1, -1)}
      />
      <View
        class="absolute bottom-0 right-0 size-8 rounded-br-(--radius-lg) border-b-4 border-r-4 border-white"
        style={corner(-1, -1)}
      />
    </View>
  );
}

/** The pairing code read, outlined where the held frame shows it. */
function LockedCode(props: { code: DetectedBarcode }) {
  const appear = createMotion({ enter: motion.enter.swap });
  const box = () => props.code.boundingBox;
  return (
    <View
      testID="scan-locked"
      accessibilityElementsHidden
      class="pointer-events-none absolute rounded-(--radius-lg) border-4 border-primary"
      style={{
        left: box().x - HIGHLIGHT_PAD,
        top: box().y - HIGHLIGHT_PAD,
        width: box().width + HIGHLIGHT_PAD * 2,
        height: box().height + HIGHLIGHT_PAD * 2,
        ...appear.style,
      }}
    />
  );
}
