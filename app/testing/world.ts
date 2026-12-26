import type {
  CommandArg,
  HandoffInvite,
  LogLine,
  LogView,
  PeerView,
  ScanDevice,
  ScanView,
  ScopeApp,
  ScopeRestarted,
  Snapshot,
  ValuesView,
  WriteReport,
} from "openrose";

export const I5_ADDRESS = "D1:02:03:04:14:87";

export const i5Device: ScanDevice = {
  address: I5_ADDRESS,
  name: "ROSE EARFREE i5",
  rssi: -52,
  seenVia: "advertisement",
  modelKey: "EARFREE_I5",
};

export const strangerDevice: ScanDevice = {
  address: "AA:BB:CC:DD:EE:FF",
  name: "JBL Flip 6",
  rssi: -70,
  seenVia: "advertisement",
  modelKey: null,
};

/** What the i5 reported on 2026-10-18 (rose_reverse live read): 100 / 98, case `FF`. */
export const i5Values: ValuesView = {
  battery: {
    left: { percent: 100, charging: false, raw: 100 },
    right: { percent: 98, charging: false, raw: 98 },
    case: null,
  },
  firmware: { display: "125", number: 125 },
  noiseMode: "anc",
  ancLevel: 3,
  transparencyLevel: 3,
  ancCycle: ["anc", "normal", "transparency"],
  eqPreset: 1,
  gameMode: false,
  multipoint: false,
  audioMode: 1,
  touchEnabled: true,
  touchActions: [
    { side: "left", gesture: "single", action: 5 },
    { side: "left", gesture: "double", action: 3 },
    { side: "right", gesture: "long", action: 7 },
  ],
  earDetection: true,
  promptVolume: 3,
};

export function snapshotOf(rev: number, over: Partial<Snapshot> = {}): Snapshot {
  return { rev, link: "idle", values: {}, pending: [], transports: [], ...over };
}

export interface PendingSend {
  command: CommandArg;
  resolve(report: WriteReport): void;
}

export interface World {
  snapshot: Snapshot;
  scan: ScanView;
  log: LogView;
  /** What a scan finds. */
  found: ScanDevice[];
  /** What a connect leads to. */
  connectTo: Partial<Snapshot>;
  calls: {
    scan: number;
    connect: string[];
    reconnect: [string, string][];
    disconnect: number;
    refresh: number;
    send: CommandArg[];
    handoffSend: CommandArg[];
    companion: boolean[];
    batterySettings: number;
    language: string[];
    handoffInvite: number;
    handoffPair: string[];
    handoffForget: string[];
    handoffClaim: number;
    restartScope: string[][];
    offAsWind: string[][];
    clearLog: number;
  };
  /** What the system answers a companion request with: the association it ends up with. */
  companionAnswer: (on: boolean) => boolean;
  /** What the user picks in the battery settings: whether the battery saver still restricts the app afterwards. */
  batterySettingsAnswer: () => boolean;
  /** What `Rose.handoffInvite` returns. */
  handoffInviteAnswer: () => Promise<HandoffInvite> | HandoffInvite;
  /** What `Rose.handoffPair` does. */
  handoffPairAnswer: (code: string) => Promise<PeerView> | PeerView;
  /** What `Rose.handoffForget` does. */
  handoffForgetAnswer: (id: string) => Promise<void> | void;
  /** What `Rose.handoffClaim` does. */
  handoffClaimAnswer: () => Promise<void> | void;
  /** What `Rose.scopeApps` returns. */
  scopeApps: ScopeApp[];
  /** What `Rose.restartScope` resolves: rejecting with `nosu` stands for no su, with `denied` for su refusing. */
  restartScopeAnswer: (packages: string[]) => Promise<ScopeRestarted[]> | ScopeRestarted[];
  /** Sends that wait for the test to answer them. */
  pendingSends: PendingSend[];
  /** Sends to the holder's session that wait for the test to answer them. */
  pendingRemoteSends: PendingSend[];
  /** Replaces the snapshot, with a higher revision. */
  update(over: Partial<Snapshot>): void;
}

export function createWorld(): World {
  let inviteSeq = 0;
  const world: World = {
    snapshot: snapshotOf(1),
    scan: { rev: 1, scanning: false, scans: 0, devices: [] },
    log: { rev: 1, total: 0, lines: [] },
    found: [i5Device, strangerDevice],
    connectTo: { link: "connected", address: I5_ADDRESS, modelKey: "EARFREE_I5", phase: "loaded", values: i5Values },
    calls: {
      scan: 0,
      connect: [],
      reconnect: [],
      disconnect: 0,
      refresh: 0,
      send: [],
      handoffSend: [],
      companion: [],
      batterySettings: 0,
      language: [],
      handoffInvite: 0,
      handoffPair: [],
      handoffForget: [],
      handoffClaim: 0,
      restartScope: [],
      offAsWind: [],
      clearLog: 0,
    },
    companionAnswer: (on) => on,
    batterySettingsAnswer: () => false,
    handoffInviteAnswer: () => {
      const n = ++inviteSeq;
      return { code: `openrose-pair:self-${n}`, size: 5, modules: new Array<boolean>(25).fill(true) };
    },
    handoffPairAnswer: () => {
      const peer: PeerView = { id: "peer-paired", name: "Xiaomi 14", online: true, holding: false };
      const current = world.snapshot.handoff;
      if (current) {
        world.update({ handoff: { ...current, peers: [...current.peers, peer] } });
      }
      return peer;
    },
    handoffForgetAnswer: (id) => {
      const current = world.snapshot.handoff;
      if (current) {
        world.update({ handoff: { ...current, peers: current.peers.filter((p) => p.id !== id) } });
      }
    },
    handoffClaimAnswer: () => {
      const current = world.snapshot.handoff;
      const nextSeq = (current?.last?.seq ?? 0) + 1;
      world.update({
        ...world.connectTo,
        handoff: current
          ? {
              ...current,
              claiming: false,
              last: { seq: nextSeq, kind: "in", peer: current.peers[0]?.name ?? null, releaseMs: 400, connectMs: 1100 },
            }
          : undefined,
      });
    },
    scopeApps: [
      { package: "com.android.bluetooth", label: "蓝牙" },
      { package: "com.xiaomi.bluetooth", label: "小米蓝牙" },
      { package: "com.milink.service", label: "互联互通服务" },
      { package: "com.android.systemui", label: "系统界面" },
    ],
    restartScopeAnswer: (packages) => packages.map((name) => ({ package: name, state: "restarted" })),
    pendingSends: [],
    pendingRemoteSends: [],
    update(over) {
      world.snapshot = { ...world.snapshot, ...over, rev: world.snapshot.rev + 1 };
    },
  };
  return world;
}

export function logLine(
  seq: number,
  kind: LogLine["kind"],
  hex: string,
  note?: string,
  opts?: { atMs?: number | null; wallMs?: number; sessionStart?: boolean },
): LogLine {
  return {
    seq,
    atMs: opts && "atMs" in opts ? opts.atMs : seq * 40,
    wallMs: opts?.wallMs ?? 1_700_000_000_000 + seq * 40,
    kind,
    hex,
    note,
    sessionStart: opts?.sessionStart ? true : null,
  };
}

/** The `modules` option for `open`: the nshm's calls answered from `world`. */
export function stubs(world: World) {
  return {
    openrose: {
      "Rose.snapshot": async () => world.snapshot,
      "Rose.scanResults": async () => world.scan,
      "Rose.log": async () => world.log,
      "Rose.clearLog": () => {
        world.calls.clearLog++;
        world.log = { rev: world.log.rev + 1, total: 0, lines: [] };
      },
      "Rose.onState": null,
      "Rose.onScan": null,
      "Rose.onLog": null,
      "Rose.follow": async () => {},
      "Rose.scan": async () => {
        world.calls.scan++;
        world.scan = { rev: world.scan.rev + 1, scanning: false, scans: world.scan.scans + 1, devices: world.found };
      },
      "Rose.connect": async (address: string) => {
        world.calls.connect.push(address);
        world.update(world.connectTo);
      },
      "Rose.reconnect": async (address: string, transport: string) => {
        world.calls.reconnect.push([address, transport]);
        world.update(world.connectTo);
      },
      "Rose.disconnect": async () => {
        world.calls.disconnect++;
        world.update({ link: "idle", address: null, modelKey: null, phase: null, values: {}, pending: [], transports: [], error: null });
      },
      "Rose.refresh": async () => {
        world.calls.refresh++;
      },
      "Rose.setCompanion": async (on: boolean) => {
        world.calls.companion.push(on);
        world.update({ companion: world.companionAnswer(on) });
      },
      "Rose.openBatterySettings": async () => {
        world.calls.batterySettings++;
        world.update({ batteryRestricted: world.batterySettingsAnswer() });
      },
      "Rose.scopeApps": async () => world.scopeApps,
      "Rose.restartScope": async (packages: string[]) => {
        world.calls.restartScope.push(packages);
        return await world.restartScopeAnswer(packages);
      },
      "Rose.setLanguage": (language: string) => {
        world.calls.language.push(language);
      },
      "Rose.setOffAsWind": (addresses: string[]) => {
        world.calls.offAsWind.push(addresses);
      },
      "Rose.send": (command: CommandArg) =>
        new Promise<WriteReport>((resolve) => {
          world.calls.send.push(command);
          world.pendingSends.push({ command, resolve });
        }),
      "Rose.handoffSend": (command: CommandArg) =>
        new Promise<WriteReport>((resolve) => {
          world.calls.handoffSend.push(command);
          world.pendingRemoteSends.push({ command, resolve });
        }),
      "Rose.handoffInvite": async () => {
        world.calls.handoffInvite++;
        return await world.handoffInviteAnswer();
      },
      "Rose.handoffPair": async (code: string) => {
        world.calls.handoffPair.push(code);
        return await world.handoffPairAnswer(code);
      },
      "Rose.handoffForget": async (id: string) => {
        world.calls.handoffForget.push(id);
        await world.handoffForgetAnswer(id);
      },
      "Rose.handoffClaim": async () => {
        world.calls.handoffClaim++;
        await world.handoffClaimAnswer();
      },
    },
  };
}

/** Polls a synchronous query of the app with real timers; steps (`press`, `waitFor`) queue behind an unanswered native call. */
export async function until(condition: () => boolean, timeoutMs = 3000): Promise<boolean> {
  const end = Date.now() + timeoutMs;
  while (!condition() && Date.now() < end) await new Promise((resolve) => setTimeout(resolve, 30));
  return condition();
}

/**
 * Presses a control whose write the test answers later. Resolves once the app has sent the command, with the
 * write to answer and the press (await it after answering). Until then the app shows its pending state.
 */
export async function pressHolding(app: { press(selector: string): Promise<void> }, world: World, selector: string) {
  const before = world.pendingSends.length;
  const done = app.press(selector);
  if (!(await until(() => world.pendingSends.length > before))) throw new Error(`${selector} sent no command`);
  return { write: world.pendingSends[before], done };
}

/** Like `pressHolding`, for a control whose command goes to the holder's session. */
export async function pressHoldingRemote(app: { press(selector: string): Promise<void> }, world: World, selector: string) {
  const before = world.pendingRemoteSends.length;
  const done = app.press(selector);
  if (!(await until(() => world.pendingRemoteSends.length > before))) throw new Error(`${selector} sent no remote command`);
  return { write: world.pendingRemoteSends[before], done };
}
