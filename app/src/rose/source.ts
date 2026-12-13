import { computed, context, type Accessor } from "nsh";
import type { ModelView, ValuesView } from "openrose";
import { modelFor } from "./model";
import {
  clearWrite,
  clearWrites,
  isPending,
  model,
  progress,
  remote,
  remoteWrites,
  sameJson,
  state,
  write,
  writeOf,
  type Writes,
} from "./store";

/** The session a control reads and writes: this device's own, or the one the holder runs for it. */
export interface Source extends Writes {
  remote: boolean;
  /** The other device that holds the headphone; null for the local session. */
  holder: Accessor<string | null>;
  modelKey: Accessor<string | null>;
  model: Accessor<ModelView | null>;
  values: Accessor<ValuesView>;
  reported<K extends keyof ValuesView>(key: K): Accessor<ValuesView[K]>;
  loaded: Accessor<boolean>;
  canWrite: Accessor<boolean>;
}

function reportedOf(values: Accessor<ValuesView>) {
  return <K extends keyof ValuesView>(key: K): Accessor<ValuesView[K]> =>
    computed(() => values()[key], { equals: sameJson });
}

const localValues = () => state().values;

export const localSource: Source = {
  remote: false,
  holder: () => null,
  modelKey: () => state().modelKey ?? null,
  model,
  values: localValues,
  reported: reportedOf(localValues),
  loaded: () => progress() === "loaded",
  canWrite: () => progress() === "connected" || progress() === "loaded",
  writeOf,
  isPending,
  clearWrite,
  clearAll: clearWrites,
  write,
};

const remoteKey = () => state().handoff?.headphone?.modelKey ?? null;
const remoteValues = () => remote()?.values ?? {};

export const remoteSource: Source = {
  remote: true,
  holder: () => state().handoff?.headphone?.holder ?? null,
  modelKey: remoteKey,
  model: () => modelFor(remoteKey()),
  values: remoteValues,
  reported: reportedOf(remoteValues),
  loaded: () => remote()?.phase === "loaded",
  canWrite: () => remote()?.phase === "responding" || remote()?.phase === "loaded",
  ...remoteWrites,
};

export const SourceContext = context<Source>(localSource);

/** The session of the nearest `SourceContext.Provider`; this device's own outside one. Call it while a component runs. */
export const useSource = (): Source => SourceContext();
