import { signal, Storage, type Accessor } from "nsh";

/** How a preference is kept in `Storage`: its saved text, read back with `parse` (`undefined`: not a value it takes). */
export interface Codec<T> {
  parse(saved: string): T | undefined;
  format(value: T): string;
}

/** A switch kept as `on` / `off`. */
export const onOff: Codec<boolean> = {
  parse: (saved) => (saved === "on" ? true : saved === "off" ? false : undefined),
  format: (on) => (on ? "on" : "off"),
};

/** One of `choices`, kept as its text. */
export function oneOf<const C extends readonly (string | number)[]>(choices: C): Codec<C[number]> {
  return {
    parse: (saved) => choices.find((choice) => String(choice) === saved),
    format: String,
  };
}

/** A list of strings kept as JSON; entries that are not strings are dropped. */
export const stringList: Codec<readonly string[]> = {
  parse: (saved) => {
    const list: unknown = JSON.parse(saved);
    return Array.isArray(list) ? list.filter((k): k is string => typeof k === "string") : undefined;
  },
  format: (list) => JSON.stringify(list),
};

/** A preference: read it as a signal; `load` takes the saved value, `set` takes the user's and saves it. */
export interface Persisted<T> extends Accessor<T> {
  /** Reads the saved value (the fallback where none is valid). A `set` while it reads wins; a failed read changes nothing. */
  load(): Promise<void>;
  /** Shows `value` at once and saves it; a failed write is dropped. */
  set(value: T): void;
}

/**
 * A preference kept in `Storage` under `key`, `fallback` until one is saved. `initial` is its value before `load`
 * (default `fallback`). `apply` puts a value into effect just before the signal shows it, from `set` or from a `load`
 * that lands.
 */
export function persisted<T>(
  key: string,
  codec: Codec<T>,
  fallback: T,
  options: { initial?: T; apply?: (value: T) => void } = {},
): Persisted<T> {
  const value = signal<T>("initial" in options ? (options.initial as T) : fallback);
  let revision = 0;
  const show = (next: T) => {
    options.apply?.(next);
    value.set(next);
  };
  return Object.assign(() => value(), {
    async load() {
      const rev = revision;
      let next: T;
      try {
        const saved = await Storage.getItem(key);
        next = (saved == null ? undefined : codec.parse(saved)) ?? fallback;
      } catch {
        return;
      }
      if (rev === revision) show(next);
    },
    set(next: T) {
      revision += 1;
      show(next);
      void Storage.setItem(key, codec.format(next)).catch(() => {});
    },
  });
}
