import plugin from 'tailwindcss/plugin';
import { cssVars } from '../../../app/theme.json';

function colors(theme: typeof cssVars.light) {
  return {
    '--or-brand': theme.primary,
    '--or-ok': theme.success,
    '--or-warn': theme.warning,
  };
}

export default plugin(({ addBase }) => {
  addBase({
    ':root': colors(cssVars.dark),
    ':root[data-theme="light"]': colors(cssVars.light),
  });
});
