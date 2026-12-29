import { token, type Tokens } from "nsh";

export type Tone = "neutral" | "primary" | "info" | "success" | "warning" | "destructive";

function readColor(name: keyof Tokens, fallback: string): string {
  const value = token(name);
  return typeof value === "string" ? value : fallback;
}

/** Reactive Miuix semantic colors backed by `app/theme.json` tokens. */
export const colors = {
  get background(): string {
    return readColor("background", "#f7f7f7");
  },
  get card(): string {
    return readColor("card", "#ffffff");
  },
  get foreground(): string {
    return readColor("foreground", "#000000");
  },
  get line(): string {
    return readColor("divider-line", "#e0e0e0");
  },
  get scrim(): string {
    return readColor("window-dimming", "rgba(0, 0, 0, 0.3)");
  },
  get destructive(): string {
    return readColor("destructive", "#e94634");
  },
  get success(): string {
    return readColor("success", "#18a058");
  },
  get warning(): string {
    return readColor("warning", "#ff7d00");
  },
  get glassPopupBorder(): string {
    return readColor("glass-popup-border", "rgba(0, 0, 0, 0.08)");
  },
};

/** Mixes a CSS color with transparency (`0`–`1`). */
export function alpha(color: string, a: number): string {
  return `color-mix(in srgb, ${color} ${Math.min(Math.max(a, 0), 1) * 100}%, transparent)`;
}
