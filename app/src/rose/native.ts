import { Rose as native } from "openrose";

declare global {
  /** A stand-in for the nshm, installed by `Sandbox.tsx` (`sandbox/install.ts`) before the app loads. */
  var __openroseSandbox: typeof native | undefined;
}

/**
 * The nshm's `Rose`. The sandbox entry (`Sandbox.tsx`) installs a stand-in on `globalThis.__openroseSandbox` before the
 * app loads, to show every model and state without a device; the shipped app never sets it.
 */
export const Rose: typeof native = globalThis.__openroseSandbox ?? native;
