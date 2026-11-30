import { signal } from "nsh";

/** The screens. `devices` is the root; the other three are the sections of one device. */
export type Route = "devices" | "home" | "more" | "diagnostics";

const current = signal<Route>("devices");
const direction = signal<"forward" | "back" | "none">("none");

/** The screen shown. */
export const route = () => current();
/** Which way the last navigation went, for the entrance motion. */
export const navDirection = () => direction();

/** Shows a screen. Going to the device from the list is forward, back to the list is back, sections are siblings. */
export function go(next: Route) {
  const from = current();
  if (from === next) return;
  direction.set(from === "devices" ? "forward" : next === "devices" ? "back" : "none");
  current.set(next);
}
