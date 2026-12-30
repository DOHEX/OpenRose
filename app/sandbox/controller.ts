import { signal, type Accessor } from "nsh";
import { registerDevSandbox, setRoseBackend } from "../src/rose/native";
import { updateOffer } from "../src/state/update";
import { createSandboxRose, type Scene } from "./rose";

const TAP_TARGET = 5;
const TAP_WINDOW_MS = 1500;

export const firstScene: Scene = {
  modelKey: "EARFREE_I5",
  stage: "loaded",
  preset: "typical",
  outcome: "confirmed",
  holder: "peer",
  prompt: "island",
  batteryRestricted: false,
};

export const sandbox = createSandboxRose(firstScene);

const active = signal(false);
const tapCount = signal(0);
let tapResetTimer: ReturnType<typeof setTimeout> | undefined;
let currentScene: Scene = firstScene;

/** Whether the runtime demo mode is currently taking over `Rose`. */
export const sandboxActive: Accessor<boolean> = active;

/** Records the latest scene shown by the picker so re-entering demo mode restores it. */
export function rememberSandboxScene(scene: Scene) {
  currentScene = scene;
}

/** Switches demo mode on or off at runtime without affecting the underlying Rust session. */
export function setSandboxActive(on: boolean) {
  if (on === active()) return;
  if (tapResetTimer !== undefined) {
    clearTimeout(tapResetTimer);
    tapResetTimer = undefined;
  }
  tapCount.set(0);
  if (on) {
    sandbox.show(currentScene);
    setRoseBackend(sandbox.rose);
    active.set(true);
  } else {
    active.set(false);
    updateOffer.set(null);
    setRoseBackend(null);
  }
}

/** Handles one tap on the About version row; toggles demo mode on the fifth consecutive tap. */
function handleVersionTap() {
  if (tapResetTimer !== undefined) clearTimeout(tapResetTimer);
  const next = tapCount() + 1;
  if (next >= TAP_TARGET) {
    setSandboxActive(!active());
    return;
  }
  tapCount.set(next);
  tapResetTimer = setTimeout(() => {
    tapCount.set(0);
    tapResetTimer = undefined;
  }, TAP_WINDOW_MS);
}

function versionSummary(): string | undefined {
  const count = tapCount();
  const on = active();
  if (count >= 2) {
    const left = TAP_TARGET - count;
    return on ? `再点 ${left} 次退出演示模式` : `再点 ${left} 次进入演示模式`;
  }
  return on ? "演示模式已开启（连点 5 次退出）" : undefined;
}

/** Installs the development demo-mode controller; only imported by `sandbox/Dev.tsx` and `sandbox/Sandbox.tsx`. */
export function installDevSandbox(options: { startActive: boolean }) {
  registerDevSandbox({
    summary: versionSummary,
    tap: handleVersionTap,
  });
  if (options.startActive) {
    setSandboxActive(true);
  }
}
