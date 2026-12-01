// A scripted stand-in for the nshm, for screenshots and review without a device: it plays a session
// (scan, connect, handshake, loaded, writes with outcomes, a raw log) through the same listeners and calls the
// real module has. `Rose.model` stays the real registry. Not shipped: only `preview/App.tsx` installs it.
import { Rose as real, type Cap, type CommandArg, type LogLine, type LogView, type ScanDevice, type ScanView, type Snapshot, type ValuesView, type WriteReport } from "openrose";

const I5 = "D1:02:03:04:14:87";
const MK2 = "40:EE:15:00:00:02";

const devices: ScanDevice[] = [
  { address: I5, name: "ROSE EARFREE i5", rssi: -48, seenVia: "advertisement", modelKey: "EARFREE_I5" },
  { address: MK2, name: "ROSE CERAMICS-MK2", rssi: -61, seenVia: "advertisement", modelKey: "CERAMICS_MK2" },
  { address: "78:4F:86:C8:41:04", name: null, rssi: -74, seenVia: "advertisement", modelKey: null },
  { address: "B0:C2:11:5A:90:3E", name: "Bose Ultra 开放式耳机", rssi: null, seenVia: "cache", modelKey: null },
];

const i5Values: ValuesView = {
  battery: { left: { percent: 100, charging: false, raw: 100 }, right: { percent: 98, charging: false, raw: 98 }, case: null },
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
    { side: "left", gesture: "triple", action: 2 },
    { side: "left", gesture: "long", action: 7 },
    { side: "right", gesture: "single", action: 5 },
    { side: "right", gesture: "double", action: 2 },
    { side: "right", gesture: "triple", action: 3 },
    { side: "right", gesture: "long", action: 7 },
  ],
  earDetection: true,
  promptVolume: 3,
};

const mk2Values: ValuesView = {
  battery: { left: { percent: 64, charging: true, raw: 64 }, right: { percent: 0, charging: false, raw: 0 }, case: { percent: 82, raw: 82 } },
  firmware: { display: "2.0.7", number: 207 },
  noiseMode: "transparency",
  ancLevel: 3,
  transparencyLevel: 1,
  eqPreset: 0,
  customEq: [0, 2, -1, 0, 3, 1, 0, -2, 0, 1],
  gameMode: true,
  multipoint: true,
  audioMode: 0,
};

const hex = (n: number) => Array.from({ length: n }, (_, i) => ((i * 37 + 11) & 0xff).toString(16).padStart(2, "0")).join("");

/** What a write to each command does: the capability's report afterwards, and how the session would call it. */
function outcome(command: CommandArg): { result: WriteReport["result"]; apply?: (v: ValuesView) => ValuesView } {
  switch (command.kind) {
    case "setNoiseMode":
      return { result: "confirmed", apply: (v) => ({ ...v, noiseMode: command.mode }) };
    case "setAncLevel":
      return { result: "confirmed", apply: (v) => ({ ...v, ancLevel: command.value }) };
    case "setTransparencyLevel":
      return { result: "confirmed", apply: (v) => ({ ...v, transparencyLevel: command.value }) };
    case "setEqPreset":
      // The device reports a different preset than asked: a mismatch.
      return { result: "mismatch", apply: (v) => ({ ...v, eqPreset: ((command.value ?? 0) + 1) % 4 }) };
    case "setGameMode":
      // No report comes back: unconfirmed.
      return { result: "unconfirmed" };
    case "setMultipoint":
      return { result: "confirmed", apply: (v) => ({ ...v, multipoint: command.enabled, audioMode: command.enabled ? 0 : 1 }) };
    case "setAudioMode":
      return { result: "confirmed", apply: (v) => ({ ...v, audioMode: command.value, multipoint: command.value === 0 }) };
    case "setEarDetection":
      return { result: "confirmed", apply: (v) => ({ ...v, earDetection: command.enabled }) };
    case "setCustomEq":
      return { result: "confirmed", apply: (v) => ({ ...v, customEq: command.gains }) };
    default:
      return { result: "unconfirmed" };
  }
}

function capOf(command: CommandArg): Cap {
  const kind = command.kind ?? "setNoiseMode";
  const map: Record<string, Cap> = {
    setNoiseMode: "noiseMode", setAncLevel: "ancLevel", setTransparencyLevel: "transparencyLevel", setEqPreset: "eqPreset",
    setGameMode: "gameMode", setMultipoint: "multipoint", setAudioMode: "audioMode", setEarDetection: "earDetection",
    setCustomEq: "customEq", findDevice: "findDevice", setTouchAction: "touchActions", setPromptVolume: "promptVolume",
  };
  return map[kind] ?? "noiseMode";
}

export function createPreviewRose(): typeof real {
  let rev = 1;
  let snapshot: Snapshot = { rev, link: "idle", values: {}, pending: [] };
  let scan: ScanView = { rev, scanning: false, scans: 0, devices: [] };
  let log: LogView = { rev, total: 0, lines: [] };
  const state: Array<(s: Snapshot) => void> = [];
  const scans: Array<(s: ScanView) => void> = [];
  const logs: Array<(l: LogView) => void> = [];
  const sleep = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));

  const setSnapshot = (over: Partial<Snapshot>) => {
    snapshot = { ...snapshot, ...over, rev: ++rev };
    state.forEach((l) => l(snapshot));
  };
  const setScan = (over: Partial<ScanView>) => {
    scan = { ...scan, ...over, rev: ++rev };
    scans.forEach((l) => l(scan));
  };
  const addLog = (kind: LogLine["kind"], bytes: string, note?: string) => {
    const seq = log.total + 1;
    log = { rev: ++rev, total: seq, lines: [{ seq, atMs: seq * 55, kind, hex: bytes, note }, ...log.lines].slice(0, 400) };
    logs.forEach((l) => l(log));
  };

  let values: ValuesView = {};

  const stub = {
    apiVersion: () => 3,
    model: (key: string) => real.model(key),
    snapshot: () => snapshot,
    scanResults: () => scan,
    log: () => log,
    onState: (l: (s: Snapshot) => void) => {
      state.push(l);
      return () => void state.splice(state.indexOf(l), 1);
    },
    onScan: (l: (s: ScanView) => void) => {
      scans.push(l);
      return () => void scans.splice(scans.indexOf(l), 1);
    },
    onLog: (l: (v: LogView) => void) => {
      logs.push(l);
      return () => void logs.splice(logs.indexOf(l), 1);
    },
    // The fake pushes to its listeners directly; nothing to deliver.
    follow: async () => {},
    scan: async () => {
      setScan({ scanning: true, error: null });
      await sleep(1400);
      setScan({ scanning: false, scans: scan.scans + 1, devices });
    },
    connect: async (address: string) => {
      const modelKey = address === MK2 ? "CERAMICS_MK2" : "EARFREE_I5";
      const target = address === MK2 ? mk2Values : i5Values;
      log = { rev: ++rev, total: 0, lines: [] };
      setSnapshot({ link: "connecting", address, modelKey, phase: null, values: {}, pending: [], error: null });
      await sleep(700);
      setSnapshot({ link: "connected", phase: "handshaking" });
      addLog("tx", "08ee000000010a000b");
      await sleep(700);
      values = { firmware: target.firmware };
      addLog("rx", "09ff00000d0111000000010205f3");
      setSnapshot({ phase: "responding", values });
      await sleep(900);
      addLog("rx", "09ff00000101011100000164620000ffe2");
      addLog("rx", "09ff00000106020e000000010020");
      addLog("undecoded", "0902a1b2c3d4e5", "unknown record, key 02a1");
      values = target;
      setSnapshot({ phase: "loaded", values });
    },
    disconnect: async () => {
      setSnapshot({ link: "idle", address: null, modelKey: null, phase: null, values: {}, pending: [] });
    },
    refresh: async () => {},
    openBatterySettings: () => setSnapshot({ batteryRestricted: false }),
    setLanguage: () => {},
    setConnectionPrompt: () => {},
    send: async (command: CommandArg) => {
      const cap = capOf(command);
      addLog("tx", hex(10));
      setSnapshot({ pending: [cap] });
      await sleep(900);
      const out = outcome(command);
      if (out.apply) {
        values = out.apply(values);
        addLog("rx", hex(9));
      }
      setSnapshot({ pending: [], values });
      return { result: out.result } as WriteReport;
    },
  };
  return stub as unknown as typeof real;
}
