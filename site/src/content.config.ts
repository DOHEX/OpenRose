import { defineCollection } from 'astro:content';
import { z } from 'astro/zod';
import { docsLoader, i18nLoader } from '@astrojs/starlight/loaders';
import { docsSchema, i18nSchema } from '@astrojs/starlight/schema';
import { changelogLoader } from './lib/changelog';

export const collections = {
  docs: defineCollection({ loader: docsLoader(), schema: docsSchema() }),
  // Starlight's UI strings plus the site's own docs components (models.*), per locale.
  i18n: defineCollection({
    loader: i18nLoader(),
    schema: i18nSchema({
      extend: z.object({
        'models.filter': z.string(),
        'models.testedOnly': z.string(),
        'models.empty': z.string(),
        'models.level.static': z.string(),
        'models.level.read': z.string(),
        'models.level.written': z.string(),
        'models.level.confirmed': z.string(),
      }),
    }),
  }),
  changelog: defineCollection({ loader: changelogLoader() }),
};
