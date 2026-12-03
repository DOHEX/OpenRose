// Installs the sandbox's stand-in before the app's modules read `Rose` (`src/rose/native.ts`): `Sandbox.tsx` imports
// this module first, and imports run in order.
import { createSandboxRose, type Scene } from "./rose";

export const firstScene: Scene = {
  backend: "script",
  modelKey: "EARFREE_I5",
  stage: "loaded",
  preset: "typical",
  outcome: "confirmed",
  holder: "peer",
};

export const sandbox = createSandboxRose(firstScene);

globalThis.__openroseSandbox = sandbox.rose;
