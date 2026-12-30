import { Rose as native } from "openrose";

/** Runtime type of the `openrose` native module. */
export type RoseApi = typeof native;

/** Hook registered only by development entries (`sandbox/Dev.tsx`, `sandbox/Sandbox.tsx`) to toggle demo mode at runtime. */
export interface DevSandboxHost {
  readonly summary: () => string | undefined;
  tap(): void;
}

declare global {
  /** Legacy stand-in slot, checked at module load before `setRoseBackend` is called. */
  var __openroseSandbox: RoseApi | undefined;
}

let activeBackend: RoseApi = globalThis.__openroseSandbox ?? native;
let devSandbox: DevSandboxHost | null = null;
const backendListeners = new Set<() => void>();

/**
 * The active `Rose` backend. Release builds (`App.tsx`) never call `setRoseBackend` and always talk to the real
 * native module; development entries (`sandbox/Dev.tsx`, `sandbox/Sandbox.tsx`) can switch between the real module and the stand-in
 * at runtime without reloading the app.
 */
export const Rose: RoseApi = new Proxy({} as RoseApi, {
  get(_target, prop, _receiver) {
    const value = Reflect.get(activeBackend, prop, activeBackend);
    return typeof value === "function" ? value.bind(activeBackend) : value;
  },
});

/** Replaces the active `Rose` backend (`null` restores the real native module) and notifies subscribers. */
export function setRoseBackend(next: RoseApi | null) {
  const resolved = next ?? native;
  if (resolved === activeBackend) return;
  activeBackend = resolved;
  for (const listener of backendListeners) listener();
}

/** Subscribes to runtime `Rose` backend switches; returns an unsubscribe function. */
export function onRoseBackendChange(listener: () => void): () => void {
  backendListeners.add(listener);
  return () => {
    backendListeners.delete(listener);
  };
}

/** Registers the development demo-mode controller (never called by `App.tsx`). */
export function registerDevSandbox(host: DevSandboxHost) {
  devSandbox = host;
}

/** The development demo-mode controller when running a development entry, or `null` in release builds. */
export function devSandboxHost(): DevSandboxHost | null {
  return devSandbox;
}
