import { cleanup, computed, LayoutAnimation, reduceMotion, signal, untracked, type Accessor } from "nsh";
import type {
  Cap,
  CommandArg,
  HandoffInvite,
  LogView,
  PeerView,
  RemoteView,
  ScanView,
  Snapshot,
  TransportName,
  ValuesView,
  WriteReport,
  WriteResult,
} from "openrose";
import { onRoseBackendChange, Rose } from "./native";
import { toArg, type Command } from "./commands";
import { modelFor } from "./model";

/** What a failed call says: an `Error`'s message, else the thrown value as text. */
export function errorText(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

let firstReadPending = false;
function settled<T>(value: T | Promise<T>, empty: T): T {
  if (!(value instanceof Promise)) return value;
  firstReadPending = true;
  return empty;
}
const snapshot = signal<Snapshot>(settled(Rose.snapshot(), { rev: 0, link: "idle", values: {}, pending: [], transports: [] }));
const scanView = signal<ScanView>(settled(Rose.scanResults(), { rev: 0, scanning: false, scans: 0, devices: [] }));
const logView = signal<LogView>(settled(Rose.log(), { rev: 0, total: 0, lines: [] }));
const firstRead = signal(!firstReadPending);

/** The store holds Rust's state: at once with Rust, after the first `resync` with a stand-in that answers later. */
export const synced: Accessor<boolean> = firstRead;

const snapshotListeners = new Set<(next: Snapshot, prev: Snapshot) => void>();

/** Subscribes to accepted Rust snapshot updates; returns an unsubscribe function. */
export function onSnapshot(listener: (next: Snapshot, prev: Snapshot) => void): () => void {
  snapshotListeners.add(listener);
  return () => {
    snapshotListeners.delete(listener);
  };
}

function applySnapshot(next: Snapshot, force = false) {
  const prev = untracked(snapshot);
  if (force || next.rev > prev.rev) {
    snapshot.set(next);
    for (const listener of snapshotListeners) listener(next, prev);
  }
}
function applyScan(next: ScanView, force = false) {
  if (force || next.rev > untracked(scanView).rev) scanView.set(next);
}
function applyLog(next: LogView, force = false) {
  if (force || next.rev > untracked(logView).rev) logView.set(next);
}

type Unsubscribe = (() => void) | void;

let following = false;
let stopState: Unsubscribe;
let stopScan: Unsubscribe;
let logFollowers = 0;
let stopLog: Unsubscribe;
let backendEpoch = 0;

function stopIfFn(stop: Unsubscribe) {
  if (typeof stop === "function") stop();
}

function attachMainFeeds(force: boolean) {
  stopIfFn(stopState);
  stopIfFn(stopScan);
  const mine = backendEpoch;
  stopState = Rose.onState((next) => {
    if (mine === backendEpoch) applySnapshot(next);
  });
  stopScan = Rose.onScan((next) => {
    if (mine === backendEpoch) applyScan(next);
  });
  void Rose.follow();
  void resync(force);
}

function attachLogFeed(force: boolean) {
  stopIfFn(stopLog);
  stopLog = undefined;
  if (logFollowers <= 0) return;
  const mine = backendEpoch;
  stopLog = Rose.onLog((next) => {
    if (mine === backendEpoch) applyLog(next);
  });
  void (async () => {
    const current = await Rose.log();
    if (mine === backendEpoch) applyLog(current, force);
  })();
}

onRoseBackendChange(() => {
  backendEpoch += 1;
  localWrites.clearAll();
  remoteWrites.clearAll();
  if (following) {
    attachMainFeeds(true);
  } else {
    void resync(true);
  }
  if (logFollowers > 0) {
    attachLogFeed(true);
  } else {
    void (async () => {
      const mine = backendEpoch;
      const current = await Rose.log();
      if (mine === backendEpoch) applyLog(current, true);
    })();
  }
});

/**
 * Follows Rust's state and scan feeds for the life of the surface. Call it once, while components run (in `mount`'s
 * function): Rust's feed to this surface starts there.
 */
export function follow() {
  following = true;
  attachMainFeeds(false);
}

/** Reads Rust's current state again; after a call resolves, so a missed push cannot leave the UI behind. */
async function resync(force = false) {
  const mine = backendEpoch;
  const [nextSnapshot, nextScan] = await Promise.all([Rose.snapshot(), Rose.scanResults()]);
  if (mine !== backendEpoch) return;
  applySnapshot(nextSnapshot, force);
  applyScan(nextScan, force);
  if (!firstRead()) firstRead.set(true);
}

/** The connection and the device's reported values. */
export const state: Accessor<Snapshot> = snapshot;
/** The last scan. */
export const scanState: Accessor<ScanView> = scanView;
/** The raw log of the session; only follows Rust while a screen has called `followLog`. */
export const logState: Accessor<LogView> = logView;

/** Starts following the log for the current owner (a screen): reads it, then listens. */
export function followLog() {
  logFollowers += 1;
  if (logFollowers === 1) {
    attachLogFeed(false);
  } else {
    const mine = backendEpoch;
    void (async () => {
      const current = await Rose.log();
      if (mine === backendEpoch) applyLog(current);
    })();
  }
  cleanup(() => {
    logFollowers = Math.max(0, logFollowers - 1);
    if (logFollowers === 0) {
      stopIfFn(stopLog);
      stopLog = undefined;
    }
  });
}

/** Clears the diagnostic log buffer in Rust and syncs the store. */
export function clearLog() {
  Rose.clearLog();
  const mine = backendEpoch;
  void (async () => {
    const current = await Rose.log();
    if (mine === backendEpoch) applyLog(current, true);
  })();
}

/** The model of the connected or connecting device, from the model table. */
export const model = computed(() => modelFor(snapshot().modelKey));

export const sameJson = <T>(a: T, b: T) => a === b || JSON.stringify(a) === JSON.stringify(b);

/** One reported value; absent until the device reported it. Never set from a write. */
export function reported<K extends keyof ValuesView>(key: K): Accessor<ValuesView[K]> {
  return computed(() => snapshot().values[key], { equals: sameJson });
}

/** The phase the header shows: the link and the session folded into what the user waits for. */
export type Progress = "idle" | "connecting" | "connected" | "loaded" | "lost" | "failed";

export const progress = computed<Progress>(() => {
  const s = snapshot();
  switch (s.link) {
    case "idle":
      return "idle";
    case "connecting":
      return "connecting";
    case "failed":
      return "failed";
    case "lost":
      return "lost";
    default:
      return s.phase === "loaded" ? "loaded" : s.phase === "responding" ? "connected" : s.phase === "closed" ? "lost" : "connecting";
  }
});

/** A write outcome the UI shows: every one but `written`, which is the whole outcome of a command the device never reports. */
export type ShownReport = WriteReport & { result: Exclude<WriteResult, "written"> };

/** A write as the UI follows it: in flight, then the session's outcome. */
export interface WriteEntry {
  seq: number;
  phase: "inflight" | "done";
  report?: ShownReport;
}

/** The writes of one session: the one this device runs, or the one the holder runs for it. */
export interface Writes {
  writeOf(cap: Cap): WriteEntry | undefined;
  isPending(cap: Cap): boolean;
  clearWrite(cap: Cap): void;
  clearAll(): void;
  write(command: Command): Promise<WriteReport>;
}

/** How long a confirmed outcome stays visible; the others stay until the next write or a disconnect. */
const CONFIRMED_VISIBLE_MS = 1800;

function isProblem(entry: WriteEntry | undefined): boolean {
  return entry?.phase === "done" && entry.report != null && entry.report.result !== "confirmed";
}

function animateProblemLayout() {
  if (!reduceMotion()) LayoutAnimation.easeInEaseOut();
}

function createWrites(send: (command: CommandArg) => Promise<WriteReport>, sessionPending: () => readonly Cap[]): Writes {
  const entries = signal<Partial<Record<Cap, WriteEntry>>>({});
  let seqCounter = 0;
  const setEntry = (cap: Cap, entry: WriteEntry | undefined) => {
    const prev = untracked(entries)[cap];
    if (isProblem(prev) !== isProblem(entry)) animateProblemLayout();
    entries.update((all) => {
      const next = { ...all };
      if (entry) next[cap] = entry;
      else delete next[cap];
      return next;
    });
  };
  return {
    writeOf: (cap) => entries()[cap],
    isPending: (cap) => entries()[cap]?.phase === "inflight" || sessionPending().includes(cap),
    clearWrite: (cap) => setEntry(cap, undefined),
    clearAll: () => entries.set({}),
    async write(command) {
      const arg = toArg(command);
      const cap = Rose.capabilityOf(arg);
      const seq = ++seqCounter;
      setEntry(cap, { seq, phase: "inflight" });
      let report: WriteReport;
      try {
        report = await send(arg);
      } catch (error) {
        report = { result: "invalid", message: String(error) };
      }
      if (entries()[cap]?.seq === seq) {
        if (report.result === "written") setEntry(cap, undefined);
        else setEntry(cap, { seq, phase: "done", report: { ...report, result: report.result } });
        if (report.result === "confirmed") {
          setTimeout(() => {
            if (entries()[cap]?.seq === seq) setEntry(cap, undefined);
          }, CONFIRMED_VISIBLE_MS);
        }
      }
      await resync();
      return report;
    },
  };
}

const localWrites = createWrites(
  (arg) => Rose.send(arg),
  () => snapshot().pending,
);

/** The writes this device sends to the holder's session (`Rose.handoffSend`). */
export const remoteWrites: Writes = createWrites(
  (arg) => Rose.handoffSend(arg),
  () => snapshot().handoff?.headphone?.remote?.pending ?? [],
);

/** The UI's record of the latest write to a capability. */
export const writeOf = localWrites.writeOf;
/** True while a write to the capability is in flight, by the UI's call or by the session's own list. */
export const isPending = localWrites.isPending;
/** Dismisses a shown outcome. */
export const clearWrite = localWrites.clearWrite;
/** Dismisses every shown outcome. */
export const clearWrites = localWrites.clearAll;
/** Sends a command; resolves when the session has the outcome. The control keeps showing the *reported* value. */
export const write = localWrites.write;

/** The headphone another online device holds, with its session as it sends it; null when this device holds it or none does. */
export const remote: Accessor<RemoteView | null> = () => snapshot().handoff?.headphone?.remote ?? null;

/** Asks the device to report again every capability it reports on request. */
export async function refresh() {
  try {
    await Rose.refresh();
  } finally {
    await resync();
  }
}

/** Scans; the devices arrive through `scanState`. */
export async function scan() {
  try {
    await Rose.scan();
  } finally {
    await resync();
  }
}

/** Connects to a scanned device; a failure is in `state().error`. */
export async function connect(address: string) {
  clearWrites();
  try {
    await Rose.connect(address);
  } catch {
  } finally {
    await resync();
  }
}

/** Connects to the current device again over `transport` only (diagnostics); a failure is in `state().error`. */
export async function reconnect(transport: TransportName) {
  const address = untracked(snapshot).address;
  if (!address) return;
  clearWrites();
  try {
    await Rose.reconnect(address, transport);
  } catch {
  } finally {
    await resync();
  }
}

/** Ends the session and disconnects. */
export async function disconnect() {
  clearWrites();
  await Rose.disconnect();
  await resync();
}

/**
 * Turns the current device's connection notification on or off (Android). Turning it on shows the system's
 * confirmation; `state().companion` follows once the system answers. Resolves with why it could not, or null.
 */
export async function setCompanion(on: boolean): Promise<string | null> {
  try {
    await Rose.setCompanion(on);
    return null;
  } catch (e) {
    return errorText(e);
  } finally {
    await resync();
  }
}

/**
 * Opens the app's battery settings (Android), where the user lets it run in the background; `state().batteryRestricted`
 * follows when they come back. Resolves with why it could not, or null.
 */
export async function openBatterySettings(): Promise<string | null> {
  try {
    await Rose.openBatterySettings();
    return null;
  } catch (e) {
    return errorText(e);
  } finally {
    await resync();
  }
}

const claimingLocal = signal(false);

/** True while a handoff claim is running on this host (either locally initiated or reported by Rust). */
export const handoffClaiming: Accessor<boolean> = () => claimingLocal() || state().handoff?.claiming === true;

/** Moves the remembered headphone to this host. Resolves with why it could not, or null; details also appear in `state().handoff.last`. */
export async function handoffClaim(): Promise<string | null> {
  claimingLocal.set(true);
  try {
    await Rose.handoffClaim();
    return null;
  } catch (e) {
    return errorText(e);
  } finally {
    claimingLocal.set(false);
    await resync();
  }
}

/** Creates a single-use pairing code and QR matrix, valid for 10 minutes. */
export async function handoffInvite(): Promise<
  { invite: HandoffInvite; error: null } | { invite: null; error: string }
> {
  try {
    const invite = await Rose.handoffInvite();
    return { invite, error: null };
  } catch (e) {
    return { invite: null, error: errorText(e) };
  } finally {
    await resync();
  }
}

/** Pairs with the host whose pairing code this is. */
export async function handoffPair(
  code: string,
): Promise<{ peer: PeerView; error: null } | { peer: null; error: string }> {
  try {
    const peer = await Rose.handoffPair(code);
    return { peer, error: null };
  } catch (e) {
    return { peer: null, error: errorText(e) };
  } finally {
    await resync();
  }
}

/** Removes a paired device from this host's handoff group. Resolves with why it could not, or null. */
export async function handoffForget(id: string): Promise<string | null> {
  try {
    await Rose.handoffForget(id);
    return null;
  } catch (e) {
    return errorText(e);
  } finally {
    await resync();
  }
}

