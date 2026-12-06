// The LSPosed scope (Android): the system apps OpenRose's module is injected into, and restarting them as root so
// they load the module again when its hot reload did not take.
import type { ScopeApp } from "openrose";
import { Rose } from "./rose/native";

/** How a restart ended: done, no root (missing or refused), or failed with the platform's reason. */
export type ScopeRestart = { kind: "done"; count: number } | { kind: "noRoot" } | { kind: "failed"; reason: string };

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
    await Rose.restartScope(packages);
    return { kind: "done", count: packages.length };
  } catch (e) {
    const reason = reasonOf(e);
    return reason === "root" ? { kind: "noRoot" } : { kind: "failed", reason };
  }
}
