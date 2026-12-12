// HyperOS integration (Android, while the LSPosed module disguises the headphones as a Xiaomi headset;
// docs/architecture.md 5.2): what Xiaomi's screens, the device center and the headset settings page, mean by their
// noise modes on each device. Xiaomi has three (关闭 / 降噪 / 通透); on a model that also has wind, the user picks
// what 关闭 is. The app owns the choice and hands the platform the devices whose 关闭 is wind, which it keeps for a
// process a hook starts before the app's screen.
import type { NoiseModeName } from "openrose";
import { persisted, stringList } from "./persisted";
import { offers } from "./rose/model";
import { Rose } from "./rose/native";
import { model, state } from "./rose/store";

/** What 关闭 on Xiaomi's screens sets. */
export const systemOffModes = ["normal", "wind"] as const satisfies readonly NoiseModeName[];
export type SystemOff = (typeof systemOffModes)[number];

/** Devices (upper-case addresses) whose 关闭 is wind; any other is normal. */
const offAsWind = persisted("systemOffAsWind", stringList, []);

function apply() {
  void Rose.setOffAsWind([...offAsWind()]);
}

/** Hands the platform the choices the user made last; 关闭 is normal by default. */
export function initHyperos() {
  void offAsWind.load().then(apply);
}

/** Whether the HyperOS integration page applies: the module is enabled and the model has both normal and wind. */
export function hasHyperosPage(): boolean {
  const m = model();
  return (
    state().lsposed === true &&
    offers(m, "noiseMode") &&
    systemOffModes.every((mode) => m!.noiseModes.includes(mode))
  );
}

/** What 关闭 sets on the connected device. */
export function systemOff(): SystemOff {
  const address = state().address?.toUpperCase();
  return address != null && offAsWind().includes(address) ? "wind" : "normal";
}

/** Sets what 关闭 sets on the connected device and remembers it. */
export function chooseSystemOff(mode: SystemOff) {
  const address = state().address?.toUpperCase();
  if (address == null) return;
  const others = offAsWind().filter((a) => a !== address);
  offAsWind.set(mode === "wind" ? [...others, address] : others);
  apply();
}
