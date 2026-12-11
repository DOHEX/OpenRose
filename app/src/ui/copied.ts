import { cleanup, signal, type Accessor } from "nsh";

/** How long a copy's confirmation stays up, in milliseconds. */
const COPIED_MS = 2000;

/**
 * A copy button's confirmation, as `shadcn-nsh`'s own (`lib/state`'s `useCopied`, which it does not export): `mark()`
 * shows it for 2 s, a second mark restarts the wait, and the timer goes with the component.
 */
export function useCopied(): { copied: Accessor<boolean>; mark: () => void } {
  const copied = signal(false);
  let timer: number | undefined;
  cleanup(() => clearTimeout(timer));
  return {
    copied,
    mark: () => {
      copied.set(true);
      clearTimeout(timer);
      timer = setTimeout(() => copied.set(false), COPIED_MS);
    },
  };
}
