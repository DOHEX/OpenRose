import { onOff, oneOf, persisted } from "./persisted";
import { Rose } from "../rose/native";

/**
 * The connection prompt (Android; docs/architecture.md 6.5): whether a connection pops the notification up, as a
 * focus notification / super island where the system has them (`state().island`), and how long the island stays.
 * The app owns the choice and hands it to the platform, which keeps it for a process started before the app's screen.
 */

/** The island's times on screen, in seconds; HyperOS removes the island after it. */
export const islandTimeouts = [30, 60, 300, 3600] as const;
export type IslandTimeout = (typeof islandTimeouts)[number];

/** Whether a connection pops up. */
export const promptOn = persisted("connectionPrompt", onOff, true);
/** How long the island stays, in seconds. */
export const islandTimeout = persisted<IslandTimeout>("islandTimeout", oneOf(islandTimeouts), 60);

function apply() {
  void Rose.setConnectionPrompt(promptOn(), islandTimeout());
}

/** Hands the platform the choice the user made last; on by default, with the island for a minute. */
export function initPrompt() {
  void Promise.all([promptOn.load(), islandTimeout.load()]).then(apply);
}

/** Turns the connection prompt on or off and remembers it. */
export function choosePrompt(on: boolean) {
  promptOn.set(on);
  apply();
}

/** Sets how long the island stays and remembers it. */
export function chooseIslandTimeout(seconds: IslandTimeout) {
  islandTimeout.set(seconds);
  apply();
}
