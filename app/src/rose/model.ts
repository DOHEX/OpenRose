// What the UI knows about a model comes from the registry through `Rose.model`, never from a model id.
import type { Cap, ModelView, ValidationLevel } from "openrose";
import { Rose } from "./native";

const cache = new Map<string, ModelView | null>();

/** The registry description of a model; the same object for the same key, so memos on it stay quiet. */
export function modelFor(key: string | null | undefined): ModelView | null {
  if (!key) return null;
  let model = cache.get(key);
  if (model === undefined) {
    model = Rose.model(key);
    cache.set(key, model);
  }
  return model;
}

/** Whether the model's configuration builds this control. */
export function offers(model: ModelView | null | undefined, cap: Cap): boolean {
  return !!model && model.capabilities.includes(cap);
}

/** How far the model's capability has been verified on hardware. */
export function levelOf(model: ModelView | null | undefined, cap: Cap): ValidationLevel {
  return model?.validation.find((v) => v.capability === cap)?.level ?? "static";
}

/** Only `static` capabilities are experimental: no device has confirmed even a read. */
export function isExperimental(model: ModelView | null | undefined, cap: Cap): boolean {
  return levelOf(model, cap) === "static";
}

/** The firmware gate on a capability, if the model has one: the smallest version any of its thresholds names. */
export function minFirmware(model: ModelView | null | undefined, cap: Cap): number | null {
  const gates = model?.thresholds.filter((t) => t.capability === cap && t.value == null) ?? [];
  return gates.length ? Math.min(...gates.map((g) => g.minFirmware)) : null;
}

/**
 * Whether the UI explains the coupling: the registry's `audioMultipointCoupled` (multipoint is a value of the audio-mode
 * byte) on a model that shows both controls. A model with only the multipoint switch has nothing to explain.
 */
export function audioMultipointCoupled(model: ModelView | null | undefined): boolean {
  return model?.audioMultipointCoupled === true && offers(model, "multipoint") && offers(model, "audioMode");
}
