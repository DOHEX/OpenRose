import { createSandboxRose, type Scene } from "./rose";

export const firstScene: Scene = {
  modelKey: "EARFREE_I5",
  stage: "loaded",
  preset: "typical",
  outcome: "confirmed",
  holder: "peer",
};

export const sandbox = createSandboxRose(firstScene);

globalThis.__openroseSandbox = sandbox.rose;
