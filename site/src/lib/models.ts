import { parse as parseToml } from 'smol-toml';
import { parse as parseYaml } from 'yaml';
import modelsToml from '../../../fixtures/models.toml?raw';
import appLocales from '../../../app/locales/app.yml?raw';
import type { Lang } from '../i18n/landing';

export interface Model {
  /** The registry id, e.g. EARFREE_I5. */
  id: string;
  /** The name RoseLink shows, from the comment above the section. */
  name: string;
  family: string;
  /** The capabilities its configuration offers, in the app's order. */
  caps: string[];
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
const capRank = (cap: string) => {
  const i = capOrder.indexOf(capKey(cap));
  return i < 0 ? 999 : i;
};

export function capLabel(cap: string, lang: Lang): string {
  const entry = locales[capKey(cap)];
  return (lang === 'zh' ? entry?.['zh-CN'] : entry?.en) ?? cap;
}

function load(): Model[] {
  const table = parseToml(modelsToml) as Record<string, { capabilities: string[] }>;
  const models: Model[] = [];
  let heading: { name: string; family: string } | undefined;
  for (const line of modelsToml.split('\n')) {
    const comment = line.match(/^# (.+) \((\w+)\)$/);
    if (comment) heading = { name: comment[1], family: FAMILY[comment[2]] ?? comment[2] };
    const section = line.match(/^\[(\w+)\]$/);
    if (!section) continue;
    const id = section[1];
    const caps = [...(table[id]?.capabilities ?? [])].sort((a, b) => capRank(a) - capRank(b));
    models.push({ id, name: heading?.name ?? id, family: heading?.family ?? '', caps });
    heading = undefined;
  }
  return models.sort((a, b) => a.name.localeCompare(b.name));
}

export const models = load();

/** Every capability some model offers, in the app's order. */
export const capabilities = [...new Set(models.flatMap((m) => m.caps))].sort((a, b) => capRank(a) - capRank(b));

export const stats = {
  models: models.length,
  families: new Set(models.map((m) => m.family)).size,
  capabilities: capabilities.length,
};
