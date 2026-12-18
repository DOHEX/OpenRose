const API = 'https://api.github.com/repos/DOHEX/OpenRose/releases?per_page=10';
export const RELEASES_URL = 'https://github.com/DOHEX/OpenRose/releases';
const NIGHTLY_TAG = 'nightly';

export interface Asset {
  name: string;
  url: string;
  size: number;
}

export interface Release {
  version: string;
  url: string;
  date: string;
  assets: Asset[];
}

interface ApiRelease {
  tag_name: string;
  html_url: string;
  published_at: string | null;
  draft: boolean;
  prerelease: boolean;
  assets: { name: string; browser_download_url: string; size: number }[];
}

interface Releases {
  stable: Release | null;
  /** A pre-release newer than `stable`, if any. */
  beta: Release | null;
}

let cached: Promise<Releases> | undefined;

/**
 * The published releases, newest first, fetched once per build; none when GitHub cannot be reached.
 * The rolling `nightly` pre-release (.github/workflows/nightly.yml) is never offered.
 */
function releases(): Promise<Releases> {
  cached ??= (async () => {
    const none = { stable: null, beta: null };
    const token = process.env.GITHUB_TOKEN;
    try {
      const res = await fetch(API, {
        headers: {
          Accept: 'application/vnd.github+json',
          'User-Agent': 'openrose-site',
          ...(token ? { Authorization: `Bearer ${token}` } : {}),
        },
      });
      if (!res.ok) {
        console.warn(`[release] GitHub answered ${res.status}; linking to Releases instead`);
        return none;
      }
      const list = ((await res.json()) as ApiRelease[]).filter((r) => !r.draft && r.tag_name !== NIGHTLY_TAG);
      const stable = list.findIndex((r) => !r.prerelease);
      const beta = list.findIndex((r) => r.prerelease);
      return {
        stable: stable < 0 ? null : toRelease(list[stable]),
        beta: beta < 0 || (stable >= 0 && beta > stable) ? null : toRelease(list[beta]),
      };
    } catch (e) {
      console.warn(`[release] ${e}; linking to Releases instead`);
      return none;
    }
  })();
  return cached;
}

function toRelease(r: ApiRelease): Release {
  return {
    version: r.tag_name.replace(/^v/, ''),
    url: r.html_url,
    date: r.published_at ?? '',
    assets: r.assets.map((a) => ({ name: a.name, url: a.browser_download_url, size: a.size })),
  };
}

/** The newest stable release: what the page offers. Null when there is none: the page then links to Releases. */
export async function latestRelease(): Promise<Release | null> {
  return (await releases()).stable;
}

/** The newest pre-release when it is newer than the stable one, offered beside it as a beta. */
export async function latestPrerelease(): Promise<Release | null> {
  return (await releases()).beta;
}

/**
 * The asset named `<prefix><version><suffix>`, as packaging/release-notes.sh names them:
 * prefix `OpenRose-` for the app, `openrose-cli-` for the command line.
 */
export function asset(release: Release | null, prefix: string, suffix: string): Asset | undefined {
  return release?.assets.find((a) => a.name === `${prefix}${release.version}${suffix}`);
}

export function formatSize(bytes: number): string {
  return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
}
