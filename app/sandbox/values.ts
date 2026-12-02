// What a model's device reports in the sandbox: one plausible value for every capability the registry gives it,
// from the model's own option lists, so each model's screens show every control they build.
import type { BatteryView, Cap, ModelView, SlotAction, ValuesView } from "openrose";

/** A variant of the reported values. */
export type Preset = "typical" | "lowBattery" | "unreported";
export const presets: readonly Preset[] = ["typical", "lowBattery", "unreported"];

/** The firmware every gate of the model lets through, so no control is held back by a threshold. */
function firmwareFor(model: ModelView): ValuesView["firmware"] {
  const number = Math.max(100, ...model.thresholds.map((t) => t.minFirmware));
  return { display: String(number), number };
}

function batteryFor(model: ModelView, low: boolean): BatteryView {
  const cell = (percent: number, charging: boolean) => ({ percent, charging, raw: percent });
  const battery: BatteryView = {};
  if (model.batterySlots.includes("left")) battery.left = low ? cell(12, true) : cell(86, false);
  if (model.batterySlots.includes("right")) battery.right = low ? cell(8, true) : cell(81, false);
  if (model.batterySlots.includes("case")) battery.case = low ? cell(5, false) : cell(64, model.singleBattery);
  return battery;
}

function slotsFor(model: ModelView): SlotAction[] {
  const actions = model.touchActions;
  return model.touchSlots.map((slot, index) => ({
    side: slot.side,
    gesture: slot.gesture,
    action: actions.length ? actions[index % actions.length].value : 0,
  }));
}

const middle = (levels: readonly number[]) => levels[Math.floor(levels.length / 2)] ?? null;

/** The fields of `ValuesView` one capability reports. */
function reportOf(model: ModelView, cap: Cap, low: boolean): Partial<ValuesView> {
  switch (cap) {
    case "battery":
      return { battery: batteryFor(model, low) };
    case "firmware":
      return { firmware: firmwareFor(model) };
    case "noiseMode":
      return { noiseMode: model.noiseModes[0] ?? null };
    case "ancLevel":
      return { ancLevel: middle(model.ancLevels) };
    case "transparencyLevel":
      return { transparencyLevel: middle(model.transparencyLevels) };
    case "ancCycle":
      return { ancCycle: model.noiseModes.slice(0, 3) };
    case "eqPreset":
      return { eqPreset: model.eqPresets[0]?.value ?? null };
    case "customEq":
      return { customEq: [0, 2, -1, 0, 3, 1, 0, -2, 0, 1] };
    case "bassBoost":
      return { bassBoost: model.bassBoostLevels[0] ?? null };
    case "gameMode":
      return { gameMode: false };
    case "multipoint":
      return { multipoint: true };
    case "audioMode":
      return { audioMode: model.audioModes[0]?.value ?? null };
    case "touchEnabled":
      return { touchEnabled: true };
    case "touchActions":
      return { touchActions: slotsFor(model) };
    case "earDetection":
      return { earDetection: true };
    case "promptVolume":
      return { promptVolume: middle(model.promptVolumeLevels) };
    case "promptLanguage":
      return { promptLanguage: "chinese" };
    case "findDevice":
      return { findLeft: false, findRight: false };
    case "gainLevel":
      return { gainLevel: 1 };
    case "hearingProtection":
      return { hearingProtection: 1 };
    case "hideSearch":
      return { hideSearch: false };
    case "spatialAudio":
      return { spatialAudio: true, spatialMode: "fixed", spatialContent: "music" };
    case "earAdaptive":
      return { earAdaptive: true };
    case "tapControl":
      return { tapEnabled: true, tapActions: slotsFor(model) };
    case "independentMic":
      return { independentMicActive: false, independentMicMode: false };
    case "timeSync":
      return {};
  }
}

/** The capabilities `unreported` keeps: the device answered the handshake but nothing else yet. */
const ANSWERED_FIRST: readonly Cap[] = ["battery", "firmware"];

/** What `model`'s device reports under `preset`. */
export function valuesFor(model: ModelView, preset: Preset): ValuesView {
  const caps = preset === "unreported" ? model.capabilities.filter((c) => ANSWERED_FIRST.includes(c)) : model.capabilities;
  const values: ValuesView = {};
  for (const cap of caps) Object.assign(values, reportOf(model, cap, preset === "lowBattery"));
  return values;
}
