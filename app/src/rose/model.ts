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
 * Whether the model keeps one state for the audio mode and multipoint: choosing LDAC turns multipoint off and
 * turning multipoint on selects AAC/SBC (the i3 and i5 `08 81` byte). The registry has no flag for it, so this is
 * read from the shape RoseLink gives such configurations: the ZT family, both controls, and exactly the audio modes AAC/SBC and LDAC.
 * Proposal: a `ModelSpec` flag from RoseLink's `useAudioModeNotMulDeviceMode`.
 */
export function audioMultipointCoupled(model: ModelView | null | undefined): boolean {
  if (!model || model.family !== "zt" || !offers(model, "multipoint") || !offers(model, "audioMode")) return false;
  const names = model.audioModes.map((o) => o.name).sort();
  return names.length === 2 && names[0] === "aacSbc" && names[1] === "ldac";
}
