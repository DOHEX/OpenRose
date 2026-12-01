import { reduceMotion, type MotionSpec } from "nsh";

/** Motion durations in ms. */
export const duration = { instant: 120, fast: 180, base: 240, slow: 360 } as const;

/** Distances in points. */
export const distance = { label: 4, popup: 8, item: 16 } as const;

/** True when the user asked for less motion. */
export const calm = () => reduceMotion();

/** Staggered entrance of the first rows of a list. */
export const stagger = { step: 50, cap: 10 } as const;

/** Entrance motions for screen transitions, status results, and list rows. */
export const enter = {
  fade: { keyframes: { opacity: [0, 1] }, duration: duration.base, easing: "easeOut" } satisfies MotionSpec,
  rise: {
    keyframes: { opacity: [0, 1], translateY: [distance.label, 0] },
    duration: duration.fast,
    easing: "easeOut",
  } satisfies MotionSpec,
  forward: {
    keyframes: { opacity: [0, 1], translateX: [distance.item, 0] },
    duration: duration.base,
    easing: "easeOut",
  } satisfies MotionSpec,
  back: {
    keyframes: { opacity: [0, 1], translateX: [-distance.item, 0] },
    duration: duration.base,
    easing: "easeOut",
  } satisfies MotionSpec,
  row: (index: number) =>
    ({
      keyframes: { opacity: [0, 1], translateY: [distance.popup, 0] },
      duration: duration.slow,
      delay: Math.min(index, stagger.cap) * stagger.step,
      easing: "easeOut",
    }) satisfies MotionSpec,
};
