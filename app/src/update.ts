import { appInfo, Clipboard, openUrl, signal } from "nsh";
import { oneOf, onOff, persisted, type Codec } from "./persisted";
import * as semver from "./version";
import type { Channel, Offer } from "./version";

/**
 * The update check (`docs/adr/0012-update-check.md`). At launch, at most once a day and only while the user leaves
 * it on, the app asks GitHub's Releases API for DOHEX/OpenRose's releases and offers the newest one on the channels
 * the user follows (stable by default). It only tells: the user opens the release page to update.
 */

export const RELEASES_API = "https://api.github.com/repos/DOHEX/OpenRose/releases?per_page=30";
const DAY_MS = 24 * 60 * 60 * 1000;

const timestamp: Codec<number> = {
  parse: (saved) => {
    const n = Number(saved);
    return Number.isFinite(n) ? n : undefined;
  },
  format: String,
};

const savedOffer: Codec<Offer | null> = {
  parse: (saved) => {
    const o: unknown = JSON.parse(saved);
    if (o === null) return null;
    if (typeof o !== "object") return undefined;
    const { version, channel, url, publishedAt } = o as Record<string, unknown>;
    const ch = semver.channels.find((c) => c === channel);
    if (typeof version !== "string" || !ch || typeof url !== "string" || typeof publishedAt !== "string") return undefined;
    if (semver.parseVersion(version)?.channel !== ch || !url.startsWith("https://github.com/DOHEX/OpenRose/releases/")) {
      return undefined;
    }
    return { version, channel: ch, url, publishedAt };
  },
  format: (offer) => JSON.stringify(offer),
};

/** Whether the app checks for updates at launch. On by default. */
export const updateCheckOn = persisted("updateCheck", onOff, true);

/** The newest channel the user follows: stable by default; beta also follows stable, nightly all three. */
export const updateChannel = persisted<Channel>("updateChannel", oneOf(semver.channels), "stable");

const checkedAt = persisted("updateCheckedAt", timestamp, 0);

/** The release found newer than this build, kept until a check finds none or this build reaches it. */
export const updateOffer = persisted("updateOffer", savedOffer, null);

/** The version whose notice on the 设备 tab the user closed. */
const dismissed = persisted<string>("updateDismissed", { parse: (saved) => saved, format: String }, "");

/** A check running now. */
export const checking = signal(false);

/** How this session's last check ended. */
export const lastCheck = signal<"none" | "upToDate" | "found" | "failed">("none");

const currentVersion = () => appInfo().version ?? null;

function stillNewer(offer: Offer | null): boolean {
  const current = currentVersion();
  if (!offer || !current) return false;
  const found = semver.parseVersion(offer.version);
  const installed = semver.parseVersion(current);
  if (!found || !installed) return false;
  return semver.followed(updateChannel()).includes(found.channel) && semver.isNewer(found, installed);
}

/** Reads the choices and the offer kept from earlier checks, then checks if the last check is a day old. */
export async function initUpdate() {
  await Promise.all([updateCheckOn.load(), updateChannel.load(), checkedAt.load(), updateOffer.load(), dismissed.load()]);
  if (updateOffer() && !stillNewer(updateOffer())) updateOffer.set(null);
  const since = Date.now() - checkedAt();
  if (updateCheckOn() && !(since >= 0 && since < DAY_MS)) await checkForUpdate();
}

/** Asks GitHub for the releases now and keeps what it offers. A check that fails keeps the earlier offer. */
export async function checkForUpdate() {
  const current = currentVersion();
  if (checking() || !current) return;
  checking.set(true);
  try {
    const response = await fetch(RELEASES_API, {
      headers: {
        Accept: "application/vnd.github+json",
        "X-GitHub-Api-Version": "2022-11-28",
        "User-Agent": `OpenRose/${current}`,
      },
    });
    if (!response.ok) throw new Error(`HTTP ${response.status}`);
    const releases: unknown = await response.json();
    if (!Array.isArray(releases)) throw new Error("not a list");
    const offer = semver.pickOffer(releases, current, updateChannel());
    checkedAt.set(Date.now());
    updateOffer.set(offer);
    lastCheck.set(offer ? "found" : "upToDate");
  } catch {
    lastCheck.set("failed");
  } finally {
    checking.set(false);
  }
}

/** Turns the launch check on (checking now if a day has passed) or off (forgetting the offer). */
export function chooseUpdateCheck(on: boolean) {
  updateCheckOn.set(on);
  lastCheck.set("none");
  if (!on) {
    updateOffer.set(null);
    return;
  }
  const since = Date.now() - checkedAt();
  if (!(since >= 0 && since < DAY_MS)) void checkForUpdate();
}

/** Follows another channel: the offer is checked again for it at once, if the check is on. */
export function chooseUpdateChannel(channel: Channel) {
  if (channel === updateChannel()) return;
  updateChannel.set(channel);
  lastCheck.set("none");
  if (!stillNewer(updateOffer())) updateOffer.set(null);
  if (updateCheckOn()) void checkForUpdate();
}

/** Whether the 设备 tab shows the notice: there is an offer the user has not closed. */
export const noticeShown = () => {
  const offer = updateOffer();
  return !!offer && offer.version !== dismissed();
};

/** Closes the notice for this offer's version; a newer one shows it again. */
export function dismissOffer() {
  const offer = updateOffer();
  if (offer) dismissed.set(offer.version);
}

/** Opens the offer's release page; where no browser opens it, the link goes to the clipboard instead. */
export async function openOffer(): Promise<"opened" | "copied" | null> {
  const offer = updateOffer();
  if (!offer) return null;
  try {
    if ((await openUrl(offer.url)).opened) return "opened";
  } catch {
  }
  await Clipboard.writeText(offer.url);
  return "copied";
}
