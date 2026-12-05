/** A site path under the configured base, e.g. url('docs/install/') -> /OpenRose/docs/install/. */
export function url(path = ''): string {
  const base = import.meta.env.BASE_URL.replace(/\/$/, '');
  return `${base}/${path.replace(/^\//, '')}`;
}
