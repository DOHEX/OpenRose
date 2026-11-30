import { Rose as native } from "openrose";

/**
 * The nshm's `Rose`. A preview entry (`preview/App.tsx`) may install a scripted stand-in on
 * `globalThis.__openrosePreview` before the app loads, to show every state without a device; the shipped app
 * never sets it.
 */
export const Rose: typeof native = (globalThis as { __openrosePreview?: typeof native }).__openrosePreview ?? native;
