import { reduceMotion, type MotionSpec } from "nsh";

/** Motion durations in ms. */
export const duration = { instant: 120, fast: 180, base: 240, slow: 360 } as const;

/** Distances in points. */
export const distance = { label: 4, popup: 8, item: 16 } as const;

/** True when the user asked for less motion. */
export const calm = () => reduceMotion();

/** Staggered entrance of the first rows of a list. */
export const stagger = { step: 50, cap: 10 } as const;

/** Entrance motions for alerts, status results, and list rows. */
export const enter = {
  rise: {
    keyframes: { opacity: [0, 1], translateY: [distance.label, 0] },
    duration: duration.fast,
    easing: "easeOut",
  } satisfies MotionSpec,
  row: (index: number) =>
    ({
      keyframes: { opacity: [0, 1], translateY: [distance.popup, 0] },
      duration: duration.slow,
      delay: Math.min(index, stagger.cap) * stagger.step,
      easing: "easeOut",
    }) satisfies MotionSpec,
  swap: {
    keyframes: { opacity: [0, 1], scale: [0.5, 1] },
    duration: duration.base,
    easing: "easeOut",
  } satisfies MotionSpec,
};

/** A guide's corners drawing in toward its center and back, forever, once they have popped in. */
export const breathe = (x: number, y: number) =>
  ({
    keyframes: { translateX: [0, x * distance.label], translateY: [0, y * distance.label] },
    duration: 1600,
    delay: 520,
    easing: "easeInOut",
    iterations: "infinite",
    direction: "alternate",
  }) satisfies MotionSpec;
