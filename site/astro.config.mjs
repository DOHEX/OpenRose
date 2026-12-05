// @ts-check
import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';
import tailwindcss from '@tailwindcss/vite';

const repo = 'https://github.com/DOHEX/OpenRose';

export default defineConfig({
  site: 'https://dohex.github.io',
  base: '/OpenRose',
  integrations: [
    starlight({
      title: 'OpenRose',
      description: 'ROSE / ROSESELSA 耳机的开源跨平台客户端',
      logo: { src: './src/assets/logo.svg' },
      favicon: '/favicon.svg',
      // src/pages/404.astro serves one bilingual 404 for every locale.
      disable404Route: true,
      defaultLocale: 'root',
      locales: {
        root: { label: '简体中文', lang: 'zh-CN' },
        en: { label: 'English', lang: 'en' },
      },
      social: [{ icon: 'github', label: 'GitHub', href: repo }],
      editLink: { baseUrl: `${repo}/edit/main/site/` },
      lastUpdated: true,
      customCss: ['./src/styles/global.css'],
      sidebar: [
        {
          label: '开始',
          translations: { en: 'Getting started' },
          items: ['docs', 'docs/install', 'docs/models'],
        },
        {
          label: '使用指南',
          translations: { en: 'Guides' },
          items: ['docs/hyperos', 'docs/handoff', 'docs/cli', 'docs/troubleshooting'],
        },
        {
          label: '开发',
          translations: { en: 'Development' },
          items: ['docs/dev/build', 'docs/dev/architecture', 'docs/dev/contributing'],
        },
        { slug: 'docs/changelog' },
      ],
    }),
  ],
  vite: {
    plugins: [tailwindcss()],
    // The site reads fixtures/validation.toml, app/locales and CHANGELOG.md from the repository.
    server: { fs: { allow: ['..'] } },
  },
});
