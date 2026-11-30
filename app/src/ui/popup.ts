import { durationClass, ease } from "./motion";

/** The one popup surface: menus, selects and tooltips share it. */
export const popupSurface = `min-w-40 rounded-(--radius) border border-border bg-popover p-1 shadow-lg`;

/** A popup grows from where it belongs: slightly small, slid toward its trigger, transparent; it leaves faster. */
export const popupMotion = {
  popupClass: `${popupSurface} transition ${durationClass.slow} ${ease.settle} motion-reduce:transition-none`,
  popupStartingClass: "origin-top scale-[0.97] -translate-y-2 opacity-0",
  popupEndingClass: "origin-top scale-[0.97] -translate-y-1 opacity-0",
} as const;
