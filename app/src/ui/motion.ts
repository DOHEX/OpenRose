import { reduceMotion, type MotionSpec, type MotionSpring, type ViewStyle } from "nsh";

/** Motion durations in ms. */
export const duration = { instant: 120, fast: 180, base: 240, slow: 360 } as const;

/** Distances in points. */
export const distance = { label: 4, popup: 8, item: 16 } as const;

/** True when the user asked for less motion. */
export const calm = () => reduceMotion();

/** Staggered entrance of the first rows of a list. */
export const stagger = { step: 50, cap: 10 } as const;

/** Native UI-thread springs: crisp for short reveals and swaps, gentle for larger structural travel. */
export const spring = {
  snappy: { stiffness: 460, damping: 36, mass: 1 } satisfies MotionSpring,
  gentle: { stiffness: 360, damping: 32, mass: 1 } satisfies MotionSpring,
} as const;

/** Entrance motions for alerts, status results, glyphs, and list rows. */
export const enter = {
  rise: {
    keyframes: { opacity: [0, 1], translateY: [distance.label, 0] },
    duration: duration.fast,
    spring: spring.snappy,
  } satisfies MotionSpec,
  row: (index: number) =>
    ({
      keyframes: { opacity: [0, 1], translateY: [distance.popup, 0] },
      duration: duration.slow,
      delay: Math.min(index, stagger.cap) * stagger.step,
      spring: spring.gentle,
    }) satisfies MotionSpec,
  swap: {
    keyframes: { opacity: [0, 1], scale: [0.5, 1] },
    duration: duration.base,
    spring: spring.snappy,
  } satisfies MotionSpec,
};

/** Presence transition styles for dismissible banners and offers. */
export const presence = {
  rise: {
    style: {
      opacity: 1,
      transform: [{ translateY: 0 }],
      transitionProperty: "opacity, transform",
      transitionDuration: duration.fast,
      transitionTimingFunction: "ease-out",
    } satisfies ViewStyle,
    startingStyle: { opacity: 0, transform: [{ translateY: distance.label }] } satisfies ViewStyle,
    endingStyle: { opacity: 0, transform: [{ translateY: distance.label }] } satisfies ViewStyle,
  },
} as const;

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

/** Concentric acoustic ripple expanding from a ringing earbud node. */
export const ripple = (delay: number) =>
  ({
    keyframes: { scale: [0.46, 1], opacity: [0.55, 0] },
    duration: 2100,
    delay,
    easing: "easeOut",
    iterations: "infinite",
  }) satisfies MotionSpec;
