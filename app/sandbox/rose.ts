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
  type TransportName,
  type ValuesView,
  type WriteReport,
  type WriteResult,
} from "openrose";
import { valuesFor, type Preset } from "./values";

/** Where the session stands. */
export type Stage = "list" | "connecting" | "handshaking" | "responding" | "loaded" | "lost" | "failed";
export const stages: readonly Stage[] = ["list", "connecting", "handshaking", "responding", "loaded", "lost", "failed"];

/** How the sandbox's writes end. */
export type Outcome = Extract<
  WriteResult,
  "confirmed" | "mismatch" | "unconfirmed" | "transport" | "switching" | "offline" | "outdated"
>;
export const outcomes: readonly Outcome[] = [
  "confirmed",
  "mismatch",
  "unconfirmed",
  "transport",
  "switching",
  "offline",
  "outdated",
];

/** Results only a write sent to another device can end with; this device's own session ends those as confirmed. */
const remoteOnly: readonly Outcome[] = ["switching", "offline", "outdated"];

/** What a holder's session takes from another device (`rose-handoff`'s `RemoteCommand`). */
const remoteKinds: readonly CommandKind[] = [
  "setNoiseMode",
  "setAncLevel",
  "setTransparencyLevel",
  "setEqPreset",
  "setBassBoost",
  "setGameMode",
  "setSpatialAudio",
  "setSpatialMode",
  "setSpatialContent",
  "findDevice",
];

/** Who holds the handoff headphone: the paired phone online with a session to control, or offline, this device, or nobody. */
export type Holder = "peer" | "here" | "nobody" | "peerOffline";
export const holders: readonly Holder[] = ["peer", "here", "nobody", "peerOffline"];

/** Which HyperOS connection prompt capability this host advertises (`Snapshot.island`). */
export type PromptSupport = "island" | "focus" | "none";
export const promptSupports: readonly PromptSupport[] = ["island", "focus", "none"];

export interface Scene {
  modelKey: string;
  stage: Stage;
  preset: Preset;
  outcome: Outcome;
  holder: Holder;
  prompt: PromptSupport;
  batteryRestricted: boolean;
}

const ADDRESS = "D1:02:03:04:14:87";

/** The value the device reports once a command took. */
const effects: Record<CommandKind, (v: ValuesView, c: CommandArg) => ValuesView> = {
  setNoiseMode: (v, c) => ({ ...v, noiseMode: c.mode }),
  setAncLevel: (v, c) => ({ ...v, ancLevel: c.value }),
  setTransparencyLevel: (v, c) => ({ ...v, transparencyLevel: c.value }),
  setAncCycle: (v, c) => ({ ...v, ancCycle: c.modes }),
  setEqPreset: (v, c) => ({ ...v, eqPreset: c.value }),
  setCustomEq: (v, c) => ({ ...v, customEq: c.gains }),
  setBassBoost: (v, c) => ({ ...v, bassBoost: c.value }),
  setGameMode: (v, c) => ({ ...v, gameMode: c.enabled }),
  setMultipoint: (v, c) => ({ ...v, multipoint: c.enabled }),
  setAudioMode: (v, c) => ({ ...v, audioMode: c.value }),
  setTouchEnabled: (v, c) => ({ ...v, touchEnabled: c.enabled }),
  setTouchAction: (v, c) => ({ ...v, touchActions: rebind(v.touchActions, c) }),
  setEarDetection: (v, c) => ({ ...v, earDetection: c.enabled }),
  setPromptVolume: (v, c) => ({ ...v, promptVolume: c.value }),
  setPromptLanguage: (v, c) => ({ ...v, promptLanguage: c.language }),
  findDevice: (v, c) => ({
    ...v,
    findLeft: c.target === "left" || c.target === "both",
    findRight: c.target === "right" || c.target === "both",
  }),
  setGainLevel: (v, c) => ({ ...v, gainLevel: c.value }),
  setHearingProtection: (v, c) => ({ ...v, hearingProtection: c.value }),
  setHideSearch: (v, c) => ({ ...v, hideSearch: c.enabled }),
  setSpatialAudio: (v, c) => ({ ...v, spatialAudio: c.enabled }),
  setSpatialMode: (v, c) => ({ ...v, spatialMode: c.spatialMode }),
  setSpatialContent: (v, c) => ({ ...v, spatialContent: c.spatialContent }),
  setEarAdaptive: (v, c) => ({ ...v, earAdaptive: c.enabled }),
  setTapEnabled: (v, c) => ({ ...v, tapEnabled: c.enabled }),
  setTapAction: (v, c) => ({ ...v, tapActions: rebind(v.tapActions, c) }),
  setIndependentMicActive: (v, c) => ({ ...v, independentMicActive: c.enabled }),
  setIndependentMicMode: (v, c) => ({ ...v, independentMicMode: c.enabled }),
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
  let scene = first;
  let rev = 1;
  let snapshot: Snapshot = { rev, link: "idle", values: {}, pending: [], transports: [] };
  let scan: ScanView = { rev, scanning: false, scans: 0, devices: [] };
  let log: LogView = { rev, total: 0, lines: [] };
  const stateListeners = new Set<(s: Snapshot) => void>();
  const scanListeners = new Set<(s: ScanView) => void>();
  const logListeners = new Set<(l: LogView) => void>();
  const sleep = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));
  let epoch = 0;
  let remoteEpoch = 0;
  let inviteSeq = 0;
  let peerSeq = 1;
  let handoffSeq = 1;
  let handoffPeers: PeerView[] = [{ id: "peer-xiaomi-14", name: "Xiaomi 14", online: true, holding: false }];
  let handoffClaiming = false;
  let handoffLast: HandoffEventView | null = { seq: 1, kind: "out", peer: "Xiaomi 14" };
  let remoteValues: ValuesView = {};
  let remotePending: Cap[] = [];
  let activeTransport: TransportName = "gatt";
  let companionOn = true;
  let batteryRestricted = first.batteryRestricted;
  const islandOf = (support: PromptSupport): boolean | null =>
    support === "island" ? true : support === "focus" ? false : null;
  const handoffView = (): HandoffView => ({
    name: "ThinkPad X1",
    id: "sandbox-host-01",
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
      holderOffline: scene.holder === "peerOffline" ? "Xiaomi 14" : null,
      remote: scene.holder === "peer" ? { phase: "loaded", values: remoteValues, pending: remotePending } : null,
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
  let sessionAt = 0;
  let wallClock = Date.now() - 12_000;
  const addLog = (
    kind: LogLine["kind"],
    hex: string,
    note?: string,
    opts?: { atMs?: number | null; sessionStart?: boolean },
  ) => {
    const seq = log.total + 1;
    wallClock += 55;
    const atMs = opts && "atMs" in opts ? opts.atMs : (sessionAt += 55);
    const line: LogLine = {
      seq,
      atMs,
      wallMs: wallClock,
      kind,
      hex,
      note,
      sessionStart: opts?.sessionStart ? true : null,
    };
    log = { rev: ++rev, total: seq, lines: [line, ...log.lines].slice(0, 1000) };
    logListeners.forEach((l) => l(log));
  };
  const clearLog = () => {
    log = { rev: ++rev, total: 0, lines: [] };
    logListeners.forEach((l) => l(log));
  };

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
    const device = {
      address: ADDRESS,
      modelKey: scene.modelKey,
      pending: [] as Cap[],
      transports: ["gatt", "spp"] as TransportName[],
      companion: companionOn,
      island: islandOf(scene.prompt),
      batteryRestricted,
      handoff: handoffView(),
      lsposed: true,
    };
    switch (stage) {
      case "list":
        return {
          link: "idle",
          values: {},
          pending: [],
          transports: [],
          island: islandOf(scene.prompt),
          batteryRestricted,
          handoff: handoffView(),
          lsposed: true,
        };
      case "connecting":
        return { ...device, link: "connecting", phase: null, values: {} };
      case "handshaking":
        return { ...device, link: "connected", transport: activeTransport, phase: "handshaking", values: {} };
      case "responding":
        return { ...device, link: "connected", transport: activeTransport, phase: "responding", values: { firmware: values.firmware } };
      case "loaded":
        return { ...device, link: "connected", transport: activeTransport, phase: "loaded", values };
      case "lost":
        return { ...device, link: "lost", transport: activeTransport, phase: "closed", values, error: "the device closed the link" };
      case "failed":
        return { ...device, link: "failed", phase: null, values: {}, error: "the device did not answer in 10 s" };
    }
  };

  const logSession = (mode: "connect" | "gatt" | "spp" = "connect") => {
    const model = real.model(scene.modelKey);
    const name = model?.internalName ?? scene.modelKey;
    sessionAt = 0;
    const startNote =
      mode === "gatt"
        ? `Reconnecting ${name} over BLE (${ADDRESS})`
        : mode === "spp"
          ? `Reconnecting ${name} over SPP (${ADDRESS})`
          : `Connecting ${name} (${ADDRESS})`;
    addLog("link", "", startNote, { atMs: 0, sessionStart: true });
    addLog("link", "", `${mode === "spp" ? "SPP" : "GATT"} connected in 248 ms`);
    addLog("tx", "08ee000000010a000b", "Handshake");
    addLog("rx", "09ff00000d0111000000010205f3", "Firmware 125");
    addLog("rx", "09ff00000101011100000164620000ffe2", "Battery L:100% R:98% C:--");
    addLog("undecoded", "0902a1b2c3d4e5", "unknown record, key 02a1");
  };

  const show = (next: Scene) => {
    const onlyOutcome =
      next.modelKey === scene.modelKey &&
      next.stage === scene.stage &&
      next.preset === scene.preset &&
      next.holder === scene.holder &&
      next.prompt === scene.prompt &&
      next.batteryRestricted === scene.batteryRestricted &&
      rev > 1;
    const onlyHostFacts =
      next.modelKey === scene.modelKey &&
      next.stage === scene.stage &&
      next.preset === scene.preset &&
      next.holder === scene.holder &&
      rev > 1;
    scene = next;
    batteryRestricted = next.batteryRestricted;
    if (onlyOutcome) return;
    if (onlyHostFacts) {
      setSnapshot({
        ...snapshot,
        island: islandOf(next.prompt),
        batteryRestricted,
      });
      return;
    }
    epoch += 1;
    remoteEpoch += 1;
    remotePending = [];
    const model = real.model(next.modelKey);
    remoteValues = model ? valuesFor(model, next.preset) : {};
    if (next.stage === "list") {
      clearLog();
      addLog("handoff", "", "Switched to Xiaomi 14", { atMs: null });
      setScan({ scanning: false, scans: scan.scans + 1, devices: found(), error: null });
    } else {
      clearLog();
      addLog("handoff", "", "Switched here from Xiaomi 14 (release 380 ms, connect 910 ms)", { atMs: null });
      logSession();
    }
    setSnapshot(snapshotOf(next.stage));
  };

  const rose = {
    apiVersion: () => real.apiVersion(),
    model: (key: string) => real.model(key),
    models: () => real.models(),
    capabilityOf: (command: CommandArg) => real.capabilityOf(command),
    snapshot: () => snapshot,
    scanResults: () => scan,
    log: () => log,
    clearLog: () => {
      clearLog();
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
    follow: async () => {},
    scan: async () => {
      setScan({ scanning: true, error: null });
      await sleep(1200);
      setScan({ scanning: false, scans: scan.scans + 1, devices: found() });
    },
    connect: async (address: string) => {
      if (address !== ADDRESS) throw new Error("this device is not identified");
      const mine = ++epoch;
      logSession();
      for (const stage of ["connecting", "handshaking", "responding", "loaded"] as const) {
        if (epoch !== mine) return;
        setSnapshot(snapshotOf(stage));
        await sleep(600);
      }
    },
    reconnect: async (address: string, transport: TransportName) => {
      if (address !== ADDRESS) throw new Error("this device is not identified");
      const mine = ++epoch;
      activeTransport = transport;
      logSession(transport);
      for (const stage of ["connecting", "handshaking", "responding", "loaded"] as const) {
        if (epoch !== mine) return;
        setSnapshot(snapshotOf(stage));
        await sleep(600);
      }
    },
    disconnect: async () => {
      epoch += 1;
      setSnapshot(snapshotOf("list"));
    },
    refresh: async () => {},
    setCompanion: async (on: boolean) => {
      companionOn = on;
      if (snapshot.companion != null) setSnapshot({ ...snapshot, companion: companionOn });
    },
    openBatterySettings: () => {
      batteryRestricted = false;
      scene = { ...scene, batteryRestricted: false };
      setSnapshot({ ...snapshot, batteryRestricted: false });
    },
    setLanguage: () => {},
    setConnectionPrompt: () => {},
    setOffAsWind: () => {},
    scopeApps: () => [
      { package: "com.android.bluetooth", label: "蓝牙" },
      { package: "com.xiaomi.bluetooth", label: "小米蓝牙" },
      { package: "com.milink.service", label: "小米互联通信服务" },
      { package: "com.android.systemui", label: "系统界面" },
    ],
    restartScope: async (packages: string[]) => {
      await sleep(600);
      return packages.map((pkg) => ({
        package: pkg,
        state: pkg === "com.xiaomi.bluetooth" ? "stopped" : "restarted",
      }));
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
      addLog("handoff", "", `Switched here from ${handoffPeers[0]?.name ?? "peer"} (release 420 ms, connect 980 ms)`, {
        atMs: null,
      });
      logSession();
      setSnapshot(snapshotOf("loaded"));
    },
    handoffSend: async (command: CommandArg): Promise<WriteReport> => {
      if (scene.holder !== "peer") return { result: "offline" };
      const kind = command.kind ?? "setNoiseMode";
      if (!remoteKinds.includes(kind)) return { result: "invalid", message: "this command does not go to another device" };
      const cap = real.capabilityOf(command);
      const mine = remoteEpoch;
      remotePending = [cap];
      setSnapshot({ ...snapshot, handoff: handoffView() });
      await sleep(800);
      if (remoteEpoch !== mine) return { result: "switching" };
      remotePending = [];
      const outcome = scene.outcome;
      if (remoteOnly.includes(outcome)) {
        setSnapshot({ ...snapshot, handoff: handoffView() });
        return { result: outcome };
      }
      const result: WriteResult = cap === "findDevice" && outcome !== "transport" ? "written" : outcome;
      if (outcome === "confirmed" || result === "written") remoteValues = effects[kind](remoteValues, command);
      setSnapshot({ ...snapshot, handoff: handoffView() });
      const log: LogLine[] = [
        { seq: 2, atMs: 90, wallMs: Date.now(), kind: "rx", hex: "09ff0000000a0b01", note: `Ack ${kind}` },
        { seq: 1, atMs: 40, wallMs: Date.now() - 50, kind: "tx", hex: "08ee0000000a0b01", note: kind },
      ];
      return result === "transport" ? { result, message: "the write did not go out", log } : { result, log };
    },
    send: async (command: CommandArg): Promise<WriteReport> => {
      const apply = effects[command.kind ?? "setNoiseMode"];
      const cap = real.capabilityOf(command);
      const mine = epoch;
      addLog("tx", "08ee0000000a0b01", command.kind ?? "command");
      setSnapshot({ ...snapshot, pending: [cap] });
      await sleep(800);
      if (epoch !== mine) return { result: "closed" };
      const outcome: Outcome = remoteOnly.includes(scene.outcome) ? "confirmed" : scene.outcome;
      const result: WriteResult = cap === "findDevice" && outcome !== "transport" ? "written" : outcome;
      let values = result === "confirmed" || result === "written" ? apply(snapshot.values, command) : snapshot.values;
      const custom = real.model(scene.modelKey)?.eqPresets.find((o) => o.name === "customCurve");
      if (result === "confirmed" && command.kind === "setCustomEq" && custom) {
        values = { ...values, eqPreset: custom.value };
      }
      if (result === "confirmed" || result === "mismatch") addLog("rx", "09ff0000000a0b01", `${cap} reported`);
      setSnapshot({ ...snapshot, pending: [], values });
      return result === "transport" ? { result, message: "the write did not go out" } : { result };
    },
  };
  return { rose: rose as typeof real, show };
}
