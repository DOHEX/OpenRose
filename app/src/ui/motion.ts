// The app's motion tokens: the one place durations, easings, distances and scales are written.
// Components use these names; no number or curve appears in a screen.
import { reduceMotion, type MotionSpec } from "nsh";

/** Durations in ms: a hover wash, a press or control state, moving into place, a reveal, an unhurried entrance. */
export const duration = { instant: 120, fast: 180, base: 240, slow: 360, slower: 500 } as const;

/** The same durations as Tailwind classes, for `transition` utilities. */
export const durationClass = {
  instant: "duration-[120ms]",
  fast: "duration-[180ms]",
  base: "duration-[240ms]",
  slow: "duration-[360ms]",
} as const;

/** Easings: ease-out entering, ease-in-out between two places, ease-in leaving, a soft settle for presses. */
export const ease = {
  out: "ease-out",
  inOut: "ease-in-out",
  in: "ease-in",
  settle: "ease-[cubic-bezier(0.22,1,0.36,1)]",
} as const;

/** Distances in points: a label rising, a popup sliding, items entering. */
export const distance = { label: 4, popup: 8, item: 16 } as const;

/** Press scales: a button, an icon button. Rows deepen their wash instead of scaling. */
export const press = { control: "active:scale-[0.97]", icon: "active:scale-[0.95]" } as const;

/** The classes every pressable control shares: a colour/transform transition that stops under reduced motion. */
export const feedback = `transition ${durationClass.fast} ${ease.settle} motion-reduce:transition-none motion-reduce:active:scale-100`;

/** The row wash: colours only, quick. */
export const wash = `transition-colors ${durationClass.instant} ${ease.out} motion-reduce:transition-none`;

/** True when the user asked for less motion; motions that are not Tailwind classes check it. */
export const calm = () => reduceMotion();

/** The staggered entrance of the first rows of a list: 50ms apart, capped at 10 rows. */
export const stagger = { step: 50, cap: 10 } as const;

/** Entrance motions made from the tokens above. Reduced motion lands them at once (native). */
export const enter = {
  /** Sibling sections cross-fade. */
  fade: { keyframes: { opacity: [0, 1] }, duration: duration.base, easing: "easeOut" } satisfies MotionSpec,
  /** A message or result arriving: rises a few points and fades in. */
  rise: {
    keyframes: { opacity: [0, 1], translateY: [distance.label, 0] },
    duration: duration.fast,
    easing: "easeOut",
  } satisfies MotionSpec,
  /** Going forward in history. */
  forward: {
    keyframes: { opacity: [0, 1], translateX: [distance.item, 0] },
    duration: duration.base,
    easing: "easeOut",
  } satisfies MotionSpec,
  /** Going back in history. */
  back: {
    keyframes: { opacity: [0, 1], translateX: [-distance.item, 0] },
    duration: duration.base,
    easing: "easeOut",
  } satisfies MotionSpec,
  /** A list row's wave entrance: `index` staggers it, capped. */
  row: (index: number) =>
    ({
      keyframes: { opacity: [0, 1], translateY: [distance.popup, 0] },
      duration: duration.slow,
      delay: Math.min(index, stagger.cap) * stagger.step,
      easing: "easeOut",
    }) satisfies MotionSpec,
};
