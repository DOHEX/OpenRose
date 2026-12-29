import { open, type OpenOptions } from "nsh/test";
import { I5_ADDRESS, createWorld, stubs, type World } from "./world";

/** Creates headless test helpers bound to a relative app entry path. */
export function createHarness(entry: string) {
  function openApp(options?: OpenOptions) {
    return open(entry, options);
  }

  async function start(world: World = createWorld()) {
    const app = await open(entry, { locale: "zh", modules: stubs(world), platform: "linux", width: 820, height: 640 });
    return { app, world };
  }

  async function startCompact(world: World = createWorld()) {
    const app = await open(entry, { locale: "zh", modules: stubs(world), platform: "linux", width: 460, height: 800 });
    return { app, world };
  }

  /** Opens the app, scans and connects to the i5, ending on the device home. */
  async function connected(world: World = createWorld()) {
    const { app } = await start(world);
    await app.waitFor("text:EarFeel-i5");
    await app.press("id:device-" + I5_ADDRESS);
    await app.waitFor("id:home");
    return { app, world };
  }

  function panel(world: World, blur = false, storage?: Record<string, string>) {
    return open(entry, {
      locale: "zh",
      modules: stubs(world),
      platform: "android",
      storage,
      host: {
        params: { panel: true, blur },
        handlers: { "panel.close": null, "panel.openApp": null, "panel.unblur": null },
      },
    });
  }

  return { openApp, start, startCompact, connected, panel };
}
