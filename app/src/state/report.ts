import { appInfo, Clipboard, openUrl, platform } from "nsh";
import type { Cap, LogLine, WriteResult } from "openrose";
import { formatWallTime } from "../lib/logFormat";
import { Rose } from "../rose/native";
import { onOff, persisted, stringList } from "./persisted";
import { localSource, type Source } from "../rose/source";

/**
 * Problem reports. Every setting a model's configuration offers is live; when one does not take, the user tells us.
 * A write that the device answered with another value (`mismatch`) or never reported back (`unconfirmed`) offers,
 * once per model and capability, to open the GitHub issue form filled with the model, firmware, platform, app
 * version and this session's raw log. The offer can be turned off (`problemPromptOn`); Diagnostics reports any time.
 */

export const ISSUES_URL = "https://github.com/DOHEX/OpenRose/issues";
const FORM = `${ISSUES_URL}/new?template=device-problem.yml`;
/** Characters of raw log the form gets; the whole link has to stay within what browsers and GitHub take. */
const LOG_BUDGET = 3000;

/** Whether a write that did not take offers to report it. On by default. */
export const problemPromptOn = persisted("problemPrompt", onOff, true);

/** `modelKey:cap` pairs already reported or waved away: their offer does not come back. */
const handled = persisted("problemsHandled", stringList, []);

/** Reads the user's choice and the pairs already handled. */
export function initReport() {
  void problemPromptOn.load();
  void handled.load();
}

/** Turns the offer on or off and remembers it. */
export const chooseProblemPrompt = problemPromptOn.set;

const keyOf = (cap: Cap, source: Source) => `${source.modelKey() ?? "?"}:${cap}`;

/**
 * A noise mode write answered with another mode while both earbuds were in the case: the i5 keeps its mode there
 * (docs/protocol.md), so this is the headphones' rule, not a fault to report.
 */
export function refusedInCase(cap: Cap, result: WriteResult, source: Source = localSource): boolean {
  const battery = source.values().battery;
  return cap === "noiseMode" && result === "mismatch" && battery?.left?.inCase === true && battery?.right?.inCase === true;
}

/** Whether a write outcome offers a report: it did not take, for no known reason, the offer is on, and this pair has not had it. */
export function offersReport(cap: Cap, result: WriteResult, source: Source = localSource): boolean {
  const failed = result === "mismatch" || result === "unconfirmed";
  return (
    failed &&
    !refusedInCase(cap, result, source) &&
    problemPromptOn() &&
    !!source.model() &&
    !handled().includes(keyOf(cap, source))
  );
}

/** Retires the offer for this model and capability. */
export function settleReport(cap: Cap, source: Source = localSource) {
  const key = keyOf(cap, source);
  if (handled().includes(key)) return;
  handled.set([...handled(), key]);
}

/** A raw log line as text: time, kind, optional hex and the decoded summary or note. */
export function logLineText(l: LogLine): string {
  const time = l.atMs != null ? `+${l.atMs}ms` : formatWallTime(l.wallMs, true);
  const body = l.hex ? `${l.kind} ${l.hex}` : l.kind;
  return `${time} ${body}${l.note ? ` # ${l.note}` : ""}`;
}

function logText(lines: readonly LogLine[]): string {
  const picked: string[] = [];
  let size = 0;
  for (const l of lines) {
    const text = logLineText(l);
    if (size + text.length + 1 > LOG_BUDGET) break;
    picked.push(text);
    size += text.length + 1;
  }
  return picked.reverse().join("\n");
}

/**
 * A write that did not take. `source` is the session it ran in; for a remote one `log` is the holder's lines of that
 * write, as `WriteReport.log` carried them.
 */
export interface ReportedWrite {
  cap: Cap;
  result: WriteResult;
  source?: Source;
  log?: readonly LogLine[] | null;
}

/** The issue form's link, filled from the session; `write` names the setting that did not take. */
export async function reportUrl(write?: ReportedWrite): Promise<string> {
  const source = write?.source ?? localSource;
  const m = source.model();
  const lines = source.remote ? (write?.log ?? []) : (await Rose.log()).lines;
  const name = m?.internalName ?? "?";
  const fields: Record<string, string> = {
    title: write ? `[${name}] ${write.cap}: ${write.result}` : `[${name}] `,
    model: m ? `${m.internalName} (${m.key})` : "",
    firmware: source.values().firmware?.display ?? "",
    platform: `${platform.os} ${platform.version ?? ""}`.trim(),
    version: appInfo().version ?? "",
    setting: write ? `${write.cap}: ${write.result}` : "",
    log: logText(lines),
  };
  const query = Object.entries(fields)
    .filter(([, v]) => v !== "")
    .map(([k, v]) => `${k}=${encodeURIComponent(v)}`)
    .join("&");
  return `${FORM}&${query}`;
}

/**
 * Opens the filled issue form. Where no browser opens it, the link goes to the clipboard instead.
 * Resolves with what happened; a report about a write retires that write's offer.
 */
export async function report(write?: ReportedWrite): Promise<"opened" | "copied"> {
  const url = await reportUrl(write);
  if (write) settleReport(write.cap, write.source);
  try {
    if ((await openUrl(url)).opened) return "opened";
  } catch {
  }
  await Clipboard.writeText(url);
  return "copied";
}
