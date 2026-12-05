const API = 'https://api.github.com/repos/DOHEX/OpenRose/releases?per_page=10';
export const RELEASES_URL = 'https://github.com/DOHEX/OpenRose/releases';

export interface Asset {
  name: string;
  url: string;
  size: number;
}

export interface Release {
  version: string;
  url: string;
  date: string;
  prerelease: boolean;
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

let cached: Promise<Release | null> | undefined;

/**
 * The newest published release (pre-releases included), fetched once per build.
 * Null when there is none or GitHub cannot be reached: the page then links to Releases.
 */
export function latestRelease(): Promise<Release | null> {
  cached ??= (async () => {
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
        return null;
      }
      const list = (await res.json()) as ApiRelease[];
      const r = list.find((r) => !r.draft);
      if (!r) return null;
      return {
        version: r.tag_name.replace(/^v/, ''),
        url: r.html_url,
        date: r.published_at ?? '',
        prerelease: r.prerelease,
        assets: r.assets.map((a) => ({ name: a.name, url: a.browser_download_url, size: a.size })),
      };
    } catch (e) {
      console.warn(`[release] ${e}; linking to Releases instead`);
      return null;
    }
  })();
  return cached;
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
