// The sandbox's stand-in for the nshm. Its `script` backend answers the app's calls as Rust would, from a scene the
// sandbox sets (a model, a session stage, a variant of the reported values, how writes end); its `simulator` backend
// hands them to the real nshm, whose session runs on simulated headphones (`Rose.useSimulator`). `Rose.model` and
// `Rose.models` stay the real registry. Not shipped: only `Sandbox.tsx` installs it.
import {
  Rose as real,
  type Cap,
  type CommandArg,
  type CommandKind,
  type HandoffEventView,
  type HandoffInvite,
  type HandoffView,
  type LogLine,
  type LogView,
  type PeerView,
  type ScanView,
  type Snapshot,
  type ValuesView,
  type WriteReport,
  type WriteResult,
} from "openrose";
import { valuesFor, type Preset } from "./values";

/** Where the session stands. */
export type Stage = "list" | "connecting" | "handshaking" | "responding" | "loaded" | "lost" | "failed";
export const stages: readonly Stage[] = ["list", "connecting", "handshaking", "responding", "loaded", "lost", "failed"];

/** How the sandbox's writes end. */
export type Outcome = Extract<WriteResult, "confirmed" | "mismatch" | "unconfirmed" | "transport">;
export const outcomes: readonly Outcome[] = ["confirmed", "mismatch", "unconfirmed", "transport"];

/** Who holds the handoff headphone, and whether the paired phone is online. */
export type Holder = "peer" | "here" | "nobody" | "peerOffline";
export const holders: readonly Holder[] = ["peer", "here", "nobody", "peerOffline"];

/** Who answers the app: the scripted scene, or the real session on simulated headphones. */
export type Backend = "script" | "simulator";
export const backends: readonly Backend[] = ["script", "simulator"];

export interface Scene {
  backend: Backend;
  modelKey: string;
  stage: Stage;
  preset: Preset;
  outcome: Outcome;
  holder: Holder;
}

const ADDRESS = "D1:02:03:04:14:87";

/** The capability a command writes and the value the device reports once it took it. */
const effects: Record<CommandKind, { cap: Cap; apply: (v: ValuesView, c: CommandArg) => ValuesView }> = {
  setNoiseMode: { cap: "noiseMode", apply: (v, c) => ({ ...v, noiseMode: c.mode }) },
  setAncLevel: { cap: "ancLevel", apply: (v, c) => ({ ...v, ancLevel: c.value }) },
  setTransparencyLevel: { cap: "transparencyLevel", apply: (v, c) => ({ ...v, transparencyLevel: c.value }) },
  setAncCycle: { cap: "ancCycle", apply: (v, c) => ({ ...v, ancCycle: c.modes }) },
  setEqPreset: { cap: "eqPreset", apply: (v, c) => ({ ...v, eqPreset: c.value }) },
  setCustomEq: { cap: "customEq", apply: (v, c) => ({ ...v, customEq: c.gains }) },
  setBassBoost: { cap: "bassBoost", apply: (v, c) => ({ ...v, bassBoost: c.value }) },
  setGameMode: { cap: "gameMode", apply: (v, c) => ({ ...v, gameMode: c.enabled }) },
  setMultipoint: { cap: "multipoint", apply: (v, c) => ({ ...v, multipoint: c.enabled }) },
  setAudioMode: { cap: "audioMode", apply: (v, c) => ({ ...v, audioMode: c.value }) },
  setTouchEnabled: { cap: "touchEnabled", apply: (v, c) => ({ ...v, touchEnabled: c.enabled }) },
  setTouchAction: {
    cap: "touchActions",
    apply: (v, c) => ({ ...v, touchActions: rebind(v.touchActions, c) }),
  },
  setEarDetection: { cap: "earDetection", apply: (v, c) => ({ ...v, earDetection: c.enabled }) },
  setPromptVolume: { cap: "promptVolume", apply: (v, c) => ({ ...v, promptVolume: c.value }) },
  setPromptLanguage: { cap: "promptLanguage", apply: (v, c) => ({ ...v, promptLanguage: c.language }) },
  findDevice: {
    cap: "findDevice",
    apply: (v, c) => ({
      ...v,
      findLeft: c.target === "left" || c.target === "both",
      findRight: c.target === "right" || c.target === "both",
    }),
  },
  setGainLevel: { cap: "gainLevel", apply: (v, c) => ({ ...v, gainLevel: c.value }) },
  setHearingProtection: { cap: "hearingProtection", apply: (v, c) => ({ ...v, hearingProtection: c.value }) },
  setHideSearch: { cap: "hideSearch", apply: (v, c) => ({ ...v, hideSearch: c.enabled }) },
  setSpatialAudio: { cap: "spatialAudio", apply: (v, c) => ({ ...v, spatialAudio: c.enabled }) },
  setSpatialMode: { cap: "spatialAudio", apply: (v, c) => ({ ...v, spatialMode: c.spatialMode }) },
  setSpatialContent: { cap: "spatialAudio", apply: (v, c) => ({ ...v, spatialContent: c.spatialContent }) },
  setEarAdaptive: { cap: "earAdaptive", apply: (v, c) => ({ ...v, earAdaptive: c.enabled }) },
  setTapEnabled: { cap: "tapControl", apply: (v, c) => ({ ...v, tapEnabled: c.enabled }) },
  setTapAction: { cap: "tapControl", apply: (v, c) => ({ ...v, tapActions: rebind(v.tapActions, c) }) },
  setIndependentMicActive: {
    cap: "independentMic",
    apply: (v, c) => ({ ...v, independentMicActive: c.enabled }),
  },
  setIndependentMicMode: { cap: "independentMic", apply: (v, c) => ({ ...v, independentMicMode: c.enabled }) },
};

function rebind(slots: ValuesView["touchActions"], c: CommandArg): ValuesView["touchActions"] {
  return (slots ?? []).map((s) => (s.side === c.side && s.gesture === c.gesture ? { ...s, action: c.value ?? s.action } : s));
}

/** Builds a synthetic QR-shaped matrix (finder patterns + deterministic modules) for sandbox previews. */
function fakeQr(seed: number, size = 29): boolean[] {
  const grid = new Array<boolean>(size * size).fill(false);
  const set = (r: number, c: number, dark: boolean) => {
    if (r >= 0 && r < size && c >= 0 && c < size) grid[r * size + c] = dark;
  };
  const finder = (or: number, oc: number) => {
    for (let r = -1; r <= 7; r++) {
      for (let c = -1; c <= 7; c++) {
        const border = r === -1 || r === 7 || c === -1 || c === 7;
        const outer = r === 0 || r === 6 || c === 0 || c === 6;
        const inner = r >= 2 && r <= 4 && c >= 2 && c <= 4;
        set(or + r, oc + c, !border && (outer || inner));
      }
    }
  };
  for (let r = 0; r < size; r++) {
    for (let c = 0; c < size; c++) {
      const hash = ((r * 31 + c * 17 + seed * 13) ^ (r * c + seed * 7)) & 7;
      grid[r * size + c] = hash < 4;
    }
  }
  finder(0, 0);
  finder(0, size - 7);
  finder(size - 7, 0);
  return grid;
}

/** The stand-in and the call that shows a scene through it. */
export function createSandboxRose(first: Scene): { rose: typeof real; show(scene: Scene): void } {
  // Before anything reaches the session: the real nshm's hub starts on simulated headphones, never on Bluetooth.
  real.useSimulator();
  let scene = first;
  let rev = 1;
  let snapshot: Snapshot = { rev, link: "idle", values: {}, pending: [] };
  let scan: ScanView = { rev, scanning: false, scans: 0, devices: [] };
  let log: LogView = { rev, total: 0, lines: [] };
  const stateListeners = new Set<(s: Snapshot) => void>();
  const scanListeners = new Set<(s: ScanView) => void>();
  const logListeners = new Set<(l: LogView) => void>();
  // The app's TypeScript lib predates `Promise.withResolvers`.
  const sleep = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));
  // A connect or a write that a newer scene replaced must not land.
  let epoch = 0;
  let inviteSeq = 0;
  let peerSeq = 1;
  let handoffSeq = 1;
  let handoffPeers: PeerView[] = [{ id: "peer-xiaomi-14", name: "Xiaomi 14", online: true, holding: false }];
  let handoffClaiming = false;
  let handoffLast: HandoffEventView | null = { seq: 1, kind: "out", peer: "Xiaomi 14" };
  const handoffView = (): HandoffView => ({
    name: "ThinkPad X1",
    id: "sandbox-host-01",
    // The first paired device is the one the scene's holder speaks of; devices paired in the sandbox stay online.
    peers: handoffPeers.map((p) =>
      p.id === "peer-xiaomi-14"
        ? { ...p, online: scene.holder !== "peerOffline", holding: scene.holder === "peer" }
        : p,
    ),
    headphone: {
      address: ADDRESS,
      modelKey: scene.modelKey,
      heldHere: scene.holder === "here",
      holder: scene.holder === "peer" ? "Xiaomi 14" : null,
    },
    claiming: handoffClaiming,
    last: handoffLast,
    error: null,
  });

  const setSnapshot = (next: Omit<Snapshot, "rev">) => {
    snapshot = { ...next, rev: ++rev };
    stateListeners.forEach((l) => l(snapshot));
  };
  const setScan = (over: Partial<ScanView>) => {
    scan = { ...scan, ...over, rev: ++rev };
    scanListeners.forEach((l) => l(scan));
  };
  const addLog = (kind: LogLine["kind"], hex: string, note?: string) => {
    const seq = log.total + 1;
    log = { rev: ++rev, total: seq, lines: [{ seq, atMs: seq * 55, kind, hex, note }, ...log.lines].slice(0, 400) };
    logListeners.forEach((l) => l(log));
  };
  const clearLog = () => {
    log = { rev: ++rev, total: 0, lines: [] };
    logListeners.forEach((l) => l(log));
  };
  const setLog = (next: Omit<LogView, "rev">) => {
    log = { ...next, rev: ++rev };
    logListeners.forEach((l) => l(log));
  };

  // The simulator's feeds reach the app only while it is the backend, restamped with the sandbox's revisions so the
  // store takes them over any scripted value. `seen` holds the real revisions taken, so an older push never lands;
  // -1 takes the hub's first value, revision 0.
  const simulating = () => scene.backend === "simulator";
  const seen = { state: -1, scan: -1, log: -1 };
  const takeState = (s: Snapshot) => {
    if (!simulating() || s.rev <= seen.state) return;
    seen.state = s.rev;
    setSnapshot(s);
  };
  const takeScan = (s: ScanView) => {
    if (!simulating() || s.rev <= seen.scan) return;
    seen.scan = s.rev;
    setScan(s);
  };
  const takeLog = (l: LogView) => {
    if (!simulating() || l.rev <= seen.log) return;
    seen.log = l.rev;
    setLog(l);
  };
  let followed = false;

  const found = () => {
    const model = real.model(scene.modelKey);
    return [
      { address: ADDRESS, name: model?.internalName ?? scene.modelKey, rssi: -48, seenVia: "advertisement" as const, modelKey: scene.modelKey },
      { address: "B0:C2:11:5A:90:3E", name: "Bose Ultra 开放式耳机", rssi: null, seenVia: "cache" as const, modelKey: null },
    ];
  };

  /** The snapshot of `stage` for the scene's model; the values follow the session as far as it got. */
  const snapshotOf = (stage: Stage): Omit<Snapshot, "rev"> => {
    const model = real.model(scene.modelKey);
    const values = model ? valuesFor(model, scene.preset) : {};
    const device = { address: ADDRESS, modelKey: scene.modelKey, pending: [] as Cap[], companion: null, handoff: handoffView() };
    switch (stage) {
      case "list":
        return { link: "idle", values: {}, pending: [], handoff: handoffView() };
      case "connecting":
        return { ...device, link: "connecting", phase: null, values: {} };
      case "handshaking":
        return { ...device, link: "connected", phase: "handshaking", values: {} };
      case "responding":
        return { ...device, link: "connected", phase: "responding", values: { firmware: values.firmware } };
      case "loaded":
        return { ...device, link: "connected", phase: "loaded", values };
      case "lost":
        return { ...device, link: "lost", phase: "closed", values, error: "the device closed the link" };
      case "failed":
        return { ...device, link: "failed", phase: null, values: {}, error: "the device did not answer in 10 s" };
    }
  };

  const logSession = () => {
    clearLog();
    addLog("tx", "08ee000000010a000b");
    addLog("rx", "09ff00000d0111000000010205f3");
    addLog("rx", "09ff00000101011100000164620000ffe2");
    addLog("undecoded", "0902a1b2c3d4e5", "unknown record, key 02a1");
  };

  const show = (next: Scene) => {
    const onlyOutcome =
      next.backend === scene.backend &&
      next.modelKey === scene.modelKey &&
      next.stage === scene.stage &&
      next.preset === scene.preset &&
      next.holder === scene.holder &&
      rev > 1;
    scene = next;
    // Writes read the outcome when they end: the screen stays as it is.
    if (onlyOutcome) return;
    epoch += 1;
    if (simulating()) {
      seen.state = seen.scan = seen.log = -1;
      takeState(real.snapshot());
      takeScan(real.scanResults());
      takeLog(real.log());
      return;
    }
    if (next.stage === "list") {
      clearLog();
      setScan({ scanning: false, scans: scan.scans + 1, devices: found(), error: null });
    } else {
      logSession();
    }
    setSnapshot(snapshotOf(next.stage));
  };

  const rose = {
    apiVersion: () => real.apiVersion(),
    model: (key: string) => real.model(key),
    models: () => real.models(),
    // Already on: the stand-in started the simulator.
    useSimulator: () => real.useSimulator(),
    snapshot: () => {
      if (simulating()) takeState(real.snapshot());
      return snapshot;
    },
    scanResults: () => {
      if (simulating()) takeScan(real.scanResults());
      return scan;
    },
    log: () => {
      if (simulating()) takeLog(real.log());
      return log;
    },
    onState: (l: (s: Snapshot) => void) => {
      stateListeners.add(l);
      return () => void stateListeners.delete(l);
    },
    onScan: (l: (s: ScanView) => void) => {
      scanListeners.add(l);
      return () => void scanListeners.delete(l);
    },
    onLog: (l: (v: LogView) => void) => {
      logListeners.add(l);
      return () => void logListeners.delete(l);
    },
    // Script pushes to its listeners directly; the simulator's feeds are the real nshm's, delivered by its `follow`.
    follow: async () => {
      if (!followed) {
        followed = true;
        real.onState(takeState);
        real.onScan(takeScan);
        real.onLog(takeLog);
      }
      await real.follow();
    },
    scan: async (durationMs?: number) => {
      if (simulating()) return real.scan(durationMs);
      setScan({ scanning: true, error: null });
      await sleep(1200);
      setScan({ scanning: false, scans: scan.scans + 1, devices: found() });
    },
    connect: async (address: string) => {
      if (simulating()) return real.connect(address);
      if (address !== ADDRESS) throw new Error("this device is not identified");
      const mine = ++epoch;
      logSession();
      for (const stage of ["connecting", "handshaking", "responding", "loaded"] as const) {
        if (epoch !== mine) return;
        setSnapshot(snapshotOf(stage));
        await sleep(600);
      }
    },
    disconnect: async () => {
      if (simulating()) return real.disconnect();
      epoch += 1;
      setSnapshot(snapshotOf("list"));
    },
    refresh: async (capabilities: Cap[]) => {
      if (simulating()) return real.refresh(capabilities);
    },
    setCompanion: async () => {
      throw new Error("the sandbox has no connection notification");
    },
    openBatterySettings: () => {
      throw new Error("the sandbox has no battery settings");
    },
    setLanguage: () => {},
    setConnectionPrompt: () => {},
    scopeApps: () => {
      throw new Error("the sandbox has no LSPosed scope");
    },
    restartScope: async () => {
      throw new Error("the sandbox has no LSPosed scope");
    },
    handoffInvite: async (): Promise<HandoffInvite> => {
      await sleep(200);
      const n = ++inviteSeq;
      return { code: `openrose-pair:sandbox-ticket-${n}`, size: 29, modules: fakeQr(n, 29) };
    },
    handoffPair: async (_code: string): Promise<PeerView> => {
      await sleep(400);
      const peer: PeerView = { id: `peer-sandbox-${++peerSeq}`, name: `MacBook Pro ${peerSeq}`, online: true, holding: false };
      handoffPeers = [...handoffPeers, peer];
      setSnapshot({ ...snapshot, handoff: handoffView() });
      return peer;
    },
    handoffForget: async (id: string) => {
      handoffPeers = handoffPeers.filter((p) => p.id !== id);
      setSnapshot({ ...snapshot, handoff: handoffView() });
    },
    handoffScanQr: async () => {
      await sleep(300);
      return "openrose-pair:sandbox-scanned";
    },
    handoffClaim: async () => {
      const mine = ++epoch;
      handoffClaiming = true;
      setSnapshot({ ...snapshot, handoff: handoffView() });
      await sleep(600);
      if (epoch !== mine) return;
      handoffClaiming = false;
      handoffLast = {
        seq: ++handoffSeq,
        kind: "in",
        peer: handoffPeers[0]?.name ?? null,
        releaseMs: 420,
        connectMs: 980,
      };
      logSession();
      setSnapshot(snapshotOf("loaded"));
    },
    send: async (command: CommandArg): Promise<WriteReport> => {
      if (simulating()) return real.send(command);
      const effect = effects[command.kind ?? "setNoiseMode"];
      const mine = epoch;
      addLog("tx", "08ee0000000a0b01");
      setSnapshot({ ...snapshot, pending: [effect.cap] });
      await sleep(800);
      if (epoch !== mine) return { result: "closed" };
      const result = scene.outcome;
      // A mismatch is the device reporting what it had; an unconfirmed write gets no report at all.
      let values = result === "confirmed" ? effect.apply(snapshot.values, command) : snapshot.values;
      // Like the device: writing a curve first selects the custom preset slot.
      const custom = real.model(scene.modelKey)?.eqPresets.find((o) => o.name === "customCurve");
      if (result === "confirmed" && command.kind === "setCustomEq" && custom) {
        values = { ...values, eqPreset: custom.value };
      }
      if (result === "confirmed" || result === "mismatch") addLog("rx", "09ff0000000a0b01");
      setSnapshot({ ...snapshot, pending: [], values });
      return result === "transport" ? { result, message: "the write did not go out" } : { result };
    },
  };
  return { rose: rose as typeof real, show };
}
