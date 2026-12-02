// The UI's view of the Rust session. Rust owns the connection and the device state; this module mirrors
// them in signals (Rust pushes through `onState` / `onScan` / `onLog`) and keeps only what is the UI's own:
// the write in flight per capability and the outcome the user has not yet seen away.
import { batch, computed, signal, type Accessor } from "nsh";
import type { Cap, HandoffInvite, LogView, PeerView, ScanView, Snapshot, ValuesView, WriteReport } from "openrose";
import { Rose } from "./native";
import { capabilityOf, toArg, type Command } from "./commands";
import { modelFor } from "./model";

// Rust answers at once. A test stand-in answers with a promise: the store starts empty, `follow`'s `resync` applies
// the answer and `synced` turns true then. No top-level `await`: the development bundle (hot updates) cannot hold one.
let firstReadPending = false;
function settled<T>(value: T | Promise<T>, empty: T): T {
  if (!(value instanceof Promise)) return value;
  firstReadPending = true;
  return empty;
}
const snapshot = signal<Snapshot>(settled(Rose.snapshot(), { rev: 0, link: "idle", values: {}, pending: [] }));
const scanView = signal<ScanView>(settled(Rose.scanResults(), { rev: 0, scanning: false, scans: 0, devices: [] }));
const logView = signal<LogView>(settled(Rose.log(), { rev: 0, total: 0, lines: [] }));
const firstRead = signal(!firstReadPending);

/** The store holds Rust's state: at once with Rust, after the first `resync` with a stand-in that answers later. */
export const synced: Accessor<boolean> = firstRead;

function applySnapshot(next: Snapshot) {
  if (next.rev > snapshot().rev) snapshot.set(next);
}
function applyScan(next: ScanView) {
  if (next.rev > scanView().rev) scanView.set(next);
}
function applyLog(next: LogView) {
  if (next.rev > logView().rev) logView.set(next);
}

/**
 * Follows Rust's state and scan feeds for the life of the surface. Call it once, while components run (in `mount`'s
 * function): Rust's feed to this surface starts there.
 */
export function follow() {
  Rose.onState(applySnapshot);
  Rose.onScan(applyScan);
  // Runs for the life of the surface: it is what delivers the feeds.
  void Rose.follow();
  // What changed between the first read and listening.
  void resync();
}

/** Reads Rust's current state again; after a call resolves, so a missed push cannot leave the UI behind. */
async function resync() {
  applySnapshot(await Rose.snapshot());
  applyScan(await Rose.scanResults());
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
  void Rose.log();
  Rose.onLog(applyLog);
  void (async () => applyLog(await Rose.log()))();
}

/** The model of the connected or connecting device, from the registry. */
export const model = computed(() => modelFor(snapshot().modelKey));

const sameJson = <T>(a: T, b: T) => a === b || JSON.stringify(a) === JSON.stringify(b);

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

// ---------------------------------------------------------------- writes

/** A write as the UI follows it: in flight, then the session's outcome. */
export interface WriteEntry {
  seq: number;
  phase: "inflight" | "done";
  report?: WriteReport;
}

const writes = signal<Partial<Record<Cap, WriteEntry>>>({});
let writeSeq = 0;
/** How long a confirmed outcome stays visible; the others stay until the next write or a disconnect. */
const CONFIRMED_VISIBLE_MS = 4000;

/** The UI's record of the latest write to a capability. */
export function writeOf(cap: Cap): WriteEntry | undefined {
  return writes()[cap];
}

/** True while a write to the capability is in flight, by the UI's call or by the session's own list. */
export function isPending(cap: Cap): boolean {
  return writes()[cap]?.phase === "inflight" || snapshot().pending.includes(cap);
}

function setWrite(cap: Cap, entry: WriteEntry | undefined) {
  writes.update((all) => {
    const next = { ...all };
    if (entry) next[cap] = entry;
    else delete next[cap];
    return next;
  });
}

/** Dismisses a shown outcome. */
export function clearWrite(cap: Cap) {
  setWrite(cap, undefined);
}

/** Sends a command; resolves when the session has the outcome. The control keeps showing the *reported* value. */
export async function write(command: Command): Promise<WriteReport> {
  const cap = capabilityOf(command);
  const seq = ++writeSeq;
  setWrite(cap, { seq, phase: "inflight" });
  let report: WriteReport;
  try {
    report = await Rose.send(toArg(command));
  } catch (error) {
    report = { result: "invalid", message: String(error) };
  }
  if (writes()[cap]?.seq === seq) {
    setWrite(cap, { seq, phase: "done", report });
    if (report.result === "confirmed") {
      setTimeout(() => {
        if (writes()[cap]?.seq === seq) clearWrite(cap);
      }, CONFIRMED_VISIBLE_MS);
    }
  }
  await resync();
  return report;
}

/** Asks the device to report capabilities again. */
export async function refresh(capabilities: Cap[]) {
  try {
    await Rose.refresh(capabilities);
  } finally {
    await resync();
  }
}

// ------------------------------------------------------------ connection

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
  batch(() => writes.set({}));
  try {
    await Rose.connect(address);
  } catch {
    // The snapshot carries the failure (`link: "failed"`, `error`).
  } finally {
    await resync();
  }
}

/** Ends the session and disconnects. */
export async function disconnect() {
  batch(() => writes.set({}));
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
    return e instanceof Error ? e.message : String(e);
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
    return e instanceof Error ? e.message : String(e);
  } finally {
    await resync();
  }
}

// --------------------------------------------------------------- handoff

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
    return e instanceof Error ? e.message : String(e);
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
    return { invite: null, error: e instanceof Error ? e.message : String(e) };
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
    return { peer: null, error: e instanceof Error ? e.message : String(e) };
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
    return e instanceof Error ? e.message : String(e);
  } finally {
    await resync();
  }
}

/** Opens the mobile QR scanner and resolves with the decoded string, null on cancel, or an error message. */
export async function handoffScanQr(): Promise<
  { code: string | null; error: null } | { code: null; error: string }
> {
  try {
    const code = await Rose.handoffScanQr();
    return { code: code ?? null, error: null };
  } catch (e) {
    return { code: null, error: e instanceof Error ? e.message : String(e) };
  }
}
