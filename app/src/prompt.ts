import { signal, Storage } from "nsh";
import { Rose } from "./rose/native";

/**
 * The connection prompt (Android; docs/architecture.md 6.5): whether a connection pops the notification up, as a
 * focus notification / super island where the system has them (`state().island`), and how long the island stays.
 * The app owns the choice and hands it to the platform, which keeps it for a process started before the app's screen.
 */

/** The island's times on screen, in seconds; HyperOS removes the island after it. */
export const islandTimeouts = [30, 60, 300, 3600] as const;
export type IslandTimeout = (typeof islandTimeouts)[number];

const PROMPT = "connectionPrompt";
const TIMEOUT = "islandTimeout";
const DEFAULT_TIMEOUT: IslandTimeout = 60;
let promptRev = 0;
let timeoutRev = 0;

/** Whether a connection pops up. */
export const promptOn = signal(true);
/** How long the island stays, in seconds. */
export const islandTimeout = signal<IslandTimeout>(DEFAULT_TIMEOUT);

function apply() {
  void Rose.setConnectionPrompt(promptOn(), islandTimeout());
}

/** Hands the platform the choice the user made last; on by default, with the island for a minute. */
export function initPrompt() {
  const pRev = promptRev;
  const tRev = timeoutRev;
  void Promise.all([Storage.getItem(PROMPT), Storage.getItem(TIMEOUT)])
    .then(([on, timeout]) => {
      if (promptRev === pRev) promptOn.set(on !== "off");
      if (timeoutRev === tRev) {
        islandTimeout.set(islandTimeouts.find((t) => String(t) === timeout) ?? DEFAULT_TIMEOUT);
      }
      if (promptRev === pRev || timeoutRev === tRev) apply();
    })
    .catch(() => {
      if (promptRev === pRev && timeoutRev === tRev) apply();
    });
}

/** Turns the connection prompt on or off and remembers it. */
export function choosePrompt(on: boolean) {
  promptRev += 1;
  promptOn.set(on);
  void Storage.setItem(PROMPT, on ? "on" : "off").catch(() => {});
  apply();
}

/** Sets how long the island stays and remembers it. */
export function chooseIslandTimeout(seconds: IslandTimeout) {
  timeoutRev += 1;
  islandTimeout.set(seconds);
  void Storage.setItem(TIMEOUT, String(seconds)).catch(() => {});
  apply();
}
