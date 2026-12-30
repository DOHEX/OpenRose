import type { LogLine } from "openrose";

const pad2 = (n: number) => String(n).padStart(2, "0");
const pad3 = (n: number) => String(n).padStart(3, "0");

/** Formats a continuous lowercase hex string into space-separated bytes (`09 ff 00 01`). */
export function formatHexBytes(hex: string): string {
  if (!hex) return "";
  const pairs: string[] = [];
  for (let i = 0; i < hex.length; i += 2) {
    pairs.push(hex.slice(i, i + 2).toLowerCase());
  }
  return pairs.join(" ");
}

/** Number of whole bytes encoded in `hex`. */
export function byteLength(hex: string): number {
  return Math.floor(hex.length / 2);
}

/** Local wall-clock time as `HH:MM:SS` or `HH:MM:SS.mmm`; `"—"` when unavailable. */
export function formatWallTime(wallMs: number, withMs = true): string {
  if (!Number.isFinite(wallMs) || wallMs <= 0) return "—";
  const d = new Date(wallMs);
  const base = `${pad2(d.getHours())}:${pad2(d.getMinutes())}:${pad2(d.getSeconds())}`;
  return withMs ? `${base}.${pad3(d.getMilliseconds())}` : base;
}

/**
 * Compact timestamp for a log row: `+450 ms` under 1 s, `+12.4 s` under 1 min, `+2m 05s` thereafter,
 * or wall-clock `HH:MM:SS` for events logged before any connection session started.
 */
export function formatRowTime(atMs: number | null | undefined, wallMs: number): string {
  if (atMs == null) return formatWallTime(wallMs, false);
  if (atMs < 1000) return `+${atMs} ms`;
  if (atMs < 60_000) return `+${(atMs / 1000).toFixed(1)} s`;
  const mins = Math.floor(atMs / 60_000);
  const secs = Math.floor((atMs % 60_000) / 1000);
  return `+${mins}m ${pad2(secs)}s`;
}

/** Case-insensitive match against hex (spaced or unspaced), decoded note, kind, and localized kind label. */
export function matchesLogQuery(line: LogLine, rawQuery: string, kindLabel: string): boolean {
  const query = rawQuery.trim().toLowerCase();
  if (!query) return true;
  if (line.kind.toLowerCase().includes(query)) return true;
  if (kindLabel.toLowerCase().includes(query)) return true;
  if (line.note && line.note.toLowerCase().includes(query)) return true;
  if (line.hex) {
    const compact = line.hex.toLowerCase();
    if (compact.includes(query)) return true;
    const compactQuery = query.replace(/\s+/g, "");
    if (compactQuery.length > 0 && compact.includes(compactQuery)) return true;
    if (formatHexBytes(compact).includes(query)) return true;
  }
  return false;
}
