// Typed commands for `Rose.send`. One discriminated union; the nshm checks the fields again.
import type {
  Cap,
  CommandArg,
  FindTargetName,
  GestureName,
  NoiseModeName,
  PromptLanguageName,
  SideName,
  SpatialContentName,
  SpatialModeName,
} from "openrose";

export type Command =
  | { kind: "setNoiseMode"; mode: NoiseModeName }
  | {
      kind:
        | "setAncLevel"
        | "setTransparencyLevel"
        | "setEqPreset"
        | "setBassBoost"
        | "setAudioMode"
        | "setPromptVolume"
        | "setGainLevel"
        | "setHearingProtection";
      value: number;
    }
  | { kind: "setAncCycle"; modes: NoiseModeName[] }
  | { kind: "setCustomEq"; gains: number[] }
  | {
      kind:
        | "setGameMode"
        | "setMultipoint"
        | "setTouchEnabled"
        | "setEarDetection"
        | "setHideSearch"
        | "setSpatialAudio"
        | "setEarAdaptive"
        | "setTapEnabled"
        | "setIndependentMicActive"
        | "setIndependentMicMode";
      enabled: boolean;
    }
  | { kind: "setTouchAction" | "setTapAction"; side: SideName; gesture: GestureName; value: number }
  | { kind: "setPromptLanguage"; language: PromptLanguageName }
  | { kind: "findDevice"; target: FindTargetName }
  | { kind: "setSpatialMode"; spatialMode: SpatialModeName }
  | { kind: "setSpatialContent"; spatialContent: SpatialContentName };

const capabilities: Record<Command["kind"], Cap> = {
  setNoiseMode: "noiseMode",
  setAncLevel: "ancLevel",
  setTransparencyLevel: "transparencyLevel",
  setAncCycle: "ancCycle",
  setEqPreset: "eqPreset",
  setCustomEq: "customEq",
  setBassBoost: "bassBoost",
  setGameMode: "gameMode",
  setMultipoint: "multipoint",
  setAudioMode: "audioMode",
  setTouchEnabled: "touchEnabled",
  setTouchAction: "touchActions",
  setEarDetection: "earDetection",
  setPromptVolume: "promptVolume",
  setPromptLanguage: "promptLanguage",
  findDevice: "findDevice",
  setGainLevel: "gainLevel",
  setHearingProtection: "hearingProtection",
  setHideSearch: "hideSearch",
  setSpatialAudio: "spatialAudio",
  setSpatialMode: "spatialAudio",
  setSpatialContent: "spatialAudio",
  setEarAdaptive: "earAdaptive",
  setTapEnabled: "tapControl",
  setTapAction: "tapControl",
  setIndependentMicActive: "independentMic",
  setIndependentMicMode: "independentMic",
};

/** The capability a command changes: the unit of pending state, write outcomes and validation level. */
export function capabilityOf(command: Command): Cap {
  return capabilities[command.kind];
}

/** The command as the nshm takes it. */
export function toArg(command: Command): CommandArg {
  return command;
}
