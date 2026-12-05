import { parse as parseToml } from 'smol-toml';
import { parse as parseYaml } from 'yaml';
import validationToml from '../../../fixtures/validation.toml?raw';
import appLocales from '../../../app/locales/app.yml?raw';
import type { Lang } from '../i18n/landing';

/** The verification levels of fixtures/validation.toml, lowest first. */
export const LEVELS = ['static', 'read', 'written', 'confirmed'] as const;
export type Level = (typeof LEVELS)[number];

export interface Model {
  /** The registry id, e.g. EARFREE_I5. */
  id: string;
  /** The name RoseLink shows, from the comment above the section. */
  name: string;
  family: string;
  caps: { cap: string; level: Level }[];
  /** The highest level any capability reached. */
  best: Level;
}

const FAMILY: Record<string, string> = {
  F8: 'F8',
  Zt: 'ZT',
  RsCommon: 'RS Common',
  RsCommonV2: 'RS Common V2',
};

/** Capability order, as the app's locale file lists them. */
const locales = parseYaml(appLocales) as Record<string, Record<string, string>>;
const capKey = (cap: string) => `cap.${cap[0].toLowerCase()}${cap.slice(1)}`;
const capOrder = Object.keys(locales).filter((k) => k.startsWith('cap.'));

export function capLabel(cap: string, lang: Lang): string {
  const entry = locales[capKey(cap)];
  return (lang === 'zh' ? entry?.['zh-CN'] : entry?.en) ?? cap;
}

const rank = (level: Level) => LEVELS.indexOf(level);

function load(): Model[] {
  const levels = parseToml(validationToml) as Record<string, Record<string, Level>>;
  const models: Model[] = [];
  let heading: { name: string; family: string } | undefined;
  for (const line of validationToml.split('\n')) {
    const comment = line.match(/^# (.+) \((\w+)\)$/);
    if (comment) heading = { name: comment[1], family: FAMILY[comment[2]] ?? comment[2] };
    const section = line.match(/^\[(\w+)\]$/);
    if (!section) continue;
    const id = section[1];
    const caps = Object.entries(levels[id] ?? {})
      .map(([cap, level]) => ({ cap, level }))
      .sort((a, b) => {
        const ia = capOrder.indexOf(capKey(a.cap));
        const ib = capOrder.indexOf(capKey(b.cap));
        return (ia < 0 ? 999 : ia) - (ib < 0 ? 999 : ib);
      });
    const best = caps.reduce<Level>((top, c) => (rank(c.level) > rank(top) ? c.level : top), 'static');
    models.push({ id, name: heading?.name ?? id, family: heading?.family ?? '', caps, best });
    heading = undefined;
  }
  // Tested models first, then by name.
  return models.sort((a, b) => rank(b.best) - rank(a.best) || a.name.localeCompare(b.name));
}

export const models = load();

/** Every capability some model offers, in the app's order. */
export const capabilities = [...new Set(models.flatMap((m) => m.caps.map((c) => c.cap)))].sort(
  (a, b) => capOrder.indexOf(capKey(a)) - capOrder.indexOf(capKey(b)),
);

export const stats = (() => {
  const entries = models.flatMap((m) => m.caps);
  const count = (level: Level) => entries.filter((c) => c.level === level).length;
  return {
    models: models.length,
    families: new Set(models.map((m) => m.family)).size,
    capabilities: new Set(entries.map((c) => c.cap)).size,
    entries: entries.length,
    tested: models.filter((m) => m.best !== 'static').length,
    read: count('read'),
    written: count('written'),
    confirmed: count('confirmed'),
  };
})();
