// The LSPosed scope (Android): the system apps OpenRose's module is injected into, and restarting them as root so
// they load the module again when its hot reload did not take.
import type { ScopeApp } from "openrose";
import { Rose } from "./rose/native";

/** How an app came out of a restart (`ScopeRestarted.state`). */
export type ScopeAppState = "restarted" | "stopped" | "notRunning" | "partial";

const appStates: readonly ScopeAppState[] = ["restarted", "stopped", "notRunning", "partial"];

/**
 * How a restart ended: each app's state, or why it did not run: no su to run (no root, or KernelSU / APatch hiding it
 * from an app they have not granted), su refused or left unanswered, or failed with the platform's reason.
 */
export type ScopeRestart =
  | { kind: "done"; apps: { package: string; state: ScopeAppState }[] }
  | { kind: "noSu" }
  | { kind: "denied" }
  | { kind: "failed"; reason: string };

function reasonOf(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

/** The apps of the scope, or why they could not be listed. */
export async function scopeApps(): Promise<{ apps: ScopeApp[] } | { failed: string }> {
  try {
    return { apps: await Rose.scopeApps() };
  } catch (e) {
    return { failed: reasonOf(e) };
  }
}

/** Restarts these apps of the scope (their package names) as root. */
export async function restartScope(packages: string[]): Promise<ScopeRestart> {
  try {
    const apps = await Rose.restartScope(packages);
    return {
      kind: "done",
      apps: apps.map((app) => ({
        package: app.package,
        // A state this build does not know reads as the cautious one.
        state: appStates.find((s) => s === app.state) ?? "partial",
      })),
    };
  } catch (e) {
    const reason = reasonOf(e);
    if (reason === "nosu") return { kind: "noSu" };
    if (reason === "denied") return { kind: "denied" };
    return { kind: "failed", reason };
  }
}
