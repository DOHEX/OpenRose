import { readFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import type { Loader } from 'astro/loaders';

/**
 * The repository's CHANGELOG.md as one entry, from its first version heading on:
 * the lines above it are notes for maintainers, not for readers.
 */
export function changelogLoader(): Loader {
  return {
    name: 'changelog',
    load: async ({ store, config, renderMarkdown, generateDigest, watcher }) => {
      const path = fileURLToPath(new URL('../CHANGELOG.md', config.root));
      const sync = async () => {
        const raw = await readFile(path, 'utf8');
        const start = raw.search(/^## \[/m);
        const body = start < 0 ? '' : raw.slice(start);
        store.clear();
        store.set({
          id: 'changelog',
          data: {},
          body,
          rendered: await renderMarkdown(body),
          digest: generateDigest(body),
        });
      };
      watcher?.add(path);
      watcher?.on('change', (changed) => {
        if (changed === path) void sync();
      });
      await sync();
    },
  };
}
