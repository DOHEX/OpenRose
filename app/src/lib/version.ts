/**
 * Release versions and channels (`docs/adr/0013-update-check.md`). Stable is `0.3.0` (tag `v0.3.0`), beta
 * `0.3.0-beta.N` (tag `v0.3.0-beta.N`, a GitHub prerelease), nightly `0.3.0-dev.N+g<hash>` on the rolling prerelease
 * tagged `nightly`, its version in the release's name. Build metadata is ignored.
 */

export type Channel = "stable" | "beta" | "nightly";

export const channels: readonly Channel[] = ["stable", "beta", "nightly"];

export interface Version {
  major: number;
  minor: number;
  patch: number;
  channel: Channel;
  /** The `N` of `-beta.N` or `-dev.N`; 0 for a stable version. */
  pre: number;
  /** As written, without a leading `v`. */
  text: string;
}

const VERSION = /^v?(\d+)\.(\d+)\.(\d+)(?:-(beta|dev)\.(\d+))?(?:\+[0-9A-Za-z.-]+)?$/;
const DEV_IN_TEXT = /\d+\.\d+\.\d+-dev\.\d+(?:\+[0-9A-Za-z.-]+)?/;

/** A version this app's channels use, or `null` for anything else (other prerelease kinds included). */
export function parseVersion(text: string): Version | null {
  const trimmed = text.trim();
  const m = VERSION.exec(trimmed);
  if (!m) return null;
  return {
    major: Number(m[1]),
    minor: Number(m[2]),
    patch: Number(m[3]),
    channel: m[4] === "beta" ? "beta" : m[4] === "dev" ? "nightly" : "stable",
    pre: m[5] === undefined ? 0 : Number(m[5]),
    text: trimmed.replace(/^v/, ""),
  };
}

function compareCore(a: Version, b: Version): number {
  return a.major - b.major || a.minor - b.minor || a.patch - b.patch;
}

/**
 * Whether `candidate` is newer than `current`. Within one channel this is semver order. Across channels the core
 * version decides first. At the same core a stable release passes any prerelease, and the nightly passes a beta,
 * because the rolling nightly is rebuilt from main after every release commit; a beta never passes a nightly, since
 * `0.3.0-beta.2` and an installed `0.3.0-dev.5` say nothing about which build came later.
 */
export function isNewer(candidate: Version, current: Version): boolean {
  const core = compareCore(candidate, current);
  if (core !== 0) return core > 0;
  if (candidate.channel === current.channel) return candidate.pre > current.pre;
  return candidate.channel === "stable" || (candidate.channel === "nightly" && current.channel === "beta");
}

/** The fields of a GitHub release this check reads. */
export interface Release {
  tag_name?: unknown;
  name?: unknown;
  body?: unknown;
  draft?: unknown;
  prerelease?: unknown;
  html_url?: unknown;
}

/** A release the user can update to. */
export interface Offer {
  version: string;
  channel: Channel;
  url: string;
}

const RELEASE_PAGE = "https://github.com/DOHEX/OpenRose/releases/";
const NIGHTLY_TAG = "nightly";

const text = (value: unknown): string => (typeof value === "string" ? value : "");

/** The version a release carries and its page, or `null` when it is a draft, malformed, or not one of the channels. */
export function releaseVersion(release: Release): { version: Version; url: string } | null {
  if (release.draft !== false) return null;
  const url = text(release.html_url);
  if (!url.startsWith(RELEASE_PAGE)) return null;
  const tag = text(release.tag_name);
  let version: Version | null;
  if (tag === NIGHTLY_TAG) {
    const found = DEV_IN_TEXT.exec(text(release.name)) ?? DEV_IN_TEXT.exec(text(release.body));
    version = found ? parseVersion(found[0]) : null;
    if (version?.channel !== "nightly") return null;
  } else {
    version = tag.startsWith("v") ? parseVersion(tag) : null;
    if (!version || version.channel === "nightly") return null;
  }
  if ((release.prerelease === true) !== (version.channel !== "stable")) return null;
  return { version, url };
}

/** The channels a choice follows: beta takes stable releases too, nightly all three. */
export function followed(choice: Channel): readonly Channel[] {
  return channels.slice(0, channels.indexOf(choice) + 1);
}

/**
 * The newest release on `choice`'s channels that passes `current` (ranked by `isNewer`, not by `published_at`, since
 * GitHub keeps the rolling `nightly` release's original `published_at` across edits). `null` when none is newer or
 * `current` is not a version the channels use.
 */
export function pickOffer(releases: readonly Release[], current: string, choice: Channel): Offer | null {
  const installed = parseVersion(current);
  if (!installed) return null;
  const wanted = followed(choice);
  let best: { version: Version; url: string } | null = null;
  for (const release of releases) {
    const found = releaseVersion(release);
    if (!found || !wanted.includes(found.version.channel) || !isNewer(found.version, installed)) continue;
    if (best && !isNewer(found.version, best.version)) continue;
    best = found;
  }
  return best ? { version: best.version.text, channel: best.version.channel, url: best.url } : null;
}
