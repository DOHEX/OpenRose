import { appInfo, Clipboard, openUrl, platform, signal, Storage } from "nsh";
import type { Cap, LogLine, WriteResult } from "openrose";
import { Rose } from "./rose/native";
import { model, state } from "./rose/store";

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
/** What a write to these never gets back from the device, so `unconfirmed` is their normal end. */
const NO_READBACK: readonly Cap[] = ["findDevice", "timeSync"];

const PROMPT = "problemPrompt";
const HANDLED = "problemsHandled";
let promptRev = 0;
let handledRev = 0;

/** Whether a write that did not take offers to report it. On by default. */
export const problemPromptOn = signal(true);
/** `modelKey:cap` pairs already reported or waved away: their offer does not come back. */
const handled = signal<readonly string[]>([]);

/** Reads the user's choice and the pairs already handled. */
export function initReport() {
  const pRev = promptRev;
  const hRev = handledRev;
  void Promise.all([Storage.getItem(PROMPT), Storage.getItem(HANDLED)])
    .then(([on, saved]) => {
      if (promptRev === pRev) problemPromptOn.set(on !== "off");
      if (handledRev === hRev && saved) {
        const list: unknown = JSON.parse(saved);
        if (Array.isArray(list)) handled.set(list.filter((k): k is string => typeof k === "string"));
      }
    })
    .catch(() => {});
}

/** Turns the offer on or off and remembers it. */
export function chooseProblemPrompt(on: boolean) {
  promptRev += 1;
  problemPromptOn.set(on);
  void Storage.setItem(PROMPT, on ? "on" : "off").catch(() => {});
}

const keyOf = (cap: Cap) => `${state().modelKey ?? "?"}:${cap}`;

/** Whether a write outcome offers a report: it did not take, the offer is on, and this pair has not had it. */
export function offersReport(cap: Cap, result: WriteResult): boolean {
  const failed = result === "mismatch" || (result === "unconfirmed" && !NO_READBACK.includes(cap));
  return failed && problemPromptOn() && !!model() && !handled().includes(keyOf(cap));
}

/** Retires the offer for this model and capability. */
export function settleReport(cap: Cap) {
  const key = keyOf(cap);
  if (handled().includes(key)) return;
  handledRev += 1;
  handled.update((list) => [...list, key]);
  void Storage.setItem(HANDLED, JSON.stringify(handled())).catch(() => {});
}

function logText(lines: readonly LogLine[]): string {
  const picked: string[] = [];
  let size = 0;
  // `lines` is newest first: keep the newest that fit, then put them in time order.
  for (const l of lines) {
    const text = `+${l.atMs}ms ${l.kind} ${l.hex}${l.note ? ` # ${l.note}` : ""}`;
    if (size + text.length + 1 > LOG_BUDGET) break;
    picked.push(text);
    size += text.length + 1;
  }
  return picked.reverse().join("\n");
}

/** The issue form's link, filled from the session; `write` names the setting that did not take. */
export async function reportUrl(write?: { cap: Cap; result: WriteResult }): Promise<string> {
  const m = model();
  const s = state();
  const log = await Rose.log();
  const name = m?.internalName ?? "?";
  const fields: Record<string, string> = {
    title: write ? `[${name}] ${write.cap}: ${write.result}` : `[${name}] `,
    model: m ? `${m.internalName} (${m.key})` : "",
    firmware: s.values.firmware?.display ?? "",
    platform: `${platform.os} ${platform.version ?? ""}`.trim(),
    version: appInfo().version ?? "",
    setting: write ? `${write.cap}: ${write.result}` : "",
    log: logText(log.lines),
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
export async function report(write?: { cap: Cap; result: WriteResult }): Promise<"opened" | "copied"> {
  const url = await reportUrl(write);
  if (write) settleReport(write.cap);
  try {
    if ((await openUrl(url)).opened) return "opened";
  } catch {
    // Falls through to the clipboard.
  }
  await Clipboard.writeText(url);
  return "copied";
}
