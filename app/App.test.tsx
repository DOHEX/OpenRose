import { expect, test } from "nsh/test";
import { createHarness } from "./testing/helpers";
import { I5_ADDRESS, createWorld, pressHolding, stubs, until } from "./testing/world";

const { openApp, start, startCompact, connected, panel } = createHarness("./App.tsx");

test("switching tabs fades the new one in over the old one, which then leaves", async () => {
  const { app } = await start();
  await app.waitFor("id:list");
  await app.press("id:nav-settings");
  await app.waitFor("id:settings");
  await app.waitUntil(() => !app.shows("id:list"));
  await app.press("id:nav-device");
  await app.waitFor("id:list");
  await app.waitUntil(() => !app.shows("id:settings"));
});

test("keyboard: Tab reaches the scan button and the device row, Enter presses them", async () => {
  const { app, world } = await start();
  await app.waitFor("id:list");
  expect(world.calls.scan).toBe(1);
  for (let i = 0; i < 5; i++) await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  await app.waitUntil(() => world.calls.scan === 2);
  await app.keyboard.press("tab");
  await app.keyboard.press("enter");
  await app.waitFor("id:home");
  expect(world.calls.connect).toEqual([I5_ADDRESS]);
});

test("sections share one spine: equal left edges and widths down the home", async () => {
  const { app } = await connected();
  const boxes = ["battery", "noise", "eq", "connection", "more-card"].map((id) => app.layout(`id:${id}`));
  for (const box of boxes) expect(box).not.toBeNull();
  const [first, ...rest] = boxes as NonNullable<(typeof boxes)[number]>[];
  for (const box of rest) {
    expect(box.x).toBe(first.x);
    expect(box.width).toBe(first.width);
  }
  const rows = ["noiseMode", "eqPreset", "audioMode"].map((cap) => app.layout(`id:setting-${cap}`)!);
  for (const row of rows) expect(row.x).toBe(rows[0].x);
  const tops = boxes.map((b) => b!.y);
  expect(tops).toEqual([...tops].sort((a, b) => a - b));
});

test("on a phone the page keeps clear of the safe area without a sidebar", async () => {
  const inset = { top: 30, left: 40, right: 20, bottom: 24 };
  const width = 560;
  const app = await openApp({ locale: "zh", modules: stubs(createWorld()), platform: "android", width, height: 420, safeArea: inset });
  await app.waitFor("text:EarFeel-i5");
  expect(app.shows("id:sidebar")).toBe(false);
  expect(app.layout("id:devices")!.y).toBeGreaterThanOrEqual(inset.top);
  const row = app.layout("id:device-" + I5_ADDRESS)!;
  expect(row.x).toBeGreaterThanOrEqual(inset.left + 12);
  expect(row.x + row.width).toBeLessThanOrEqual(width - inset.right - 12);

  await app.press("id:device-" + I5_ADDRESS);
  await app.waitFor("id:home");
  const battery = app.layout("id:battery")!;
  expect(battery.x).toBeGreaterThanOrEqual(inset.left + 12);
  expect(battery.x + battery.width).toBeLessThanOrEqual(width - inset.right - 12);
});

test("adaptive shell switches between sidebar on wide desktop and bottom bar on compact windows", async () => {
  const wide = await start();
  await wide.app.waitFor("id:list");
  expect(wide.app.shows("id:sidebar")).toBe(true);
  expect(wide.app.shows("id:tab-bar")).toBe(false);

  const compact = await startCompact();
  await compact.app.waitFor("id:list");
  expect(compact.app.shows("id:tab-bar")).toBe(true);
  expect(compact.app.shows("id:sidebar")).toBe(false);
  expect(compact.app.viewStyle("id:glass-nav-bar-capsule")!.cornerRadii).toBeTruthy();
  const deviceW = compact.app.layout("id:tab-device")!.width;
  const diagW = compact.app.layout("id:tab-diagnostics")!.width;
  const settingsW = compact.app.layout("id:tab-settings")!.width;
  expect(Math.abs(deviceW - diagW)).toBeLessThanOrEqual(1);
  expect(Math.abs(diagW - settingsW)).toBeLessThanOrEqual(1);
});

test("floating glass sidebar collapses into the top capsule, switches tabs, and expands back", async () => {
  const { app } = await start();
  await app.waitFor("id:list");
  const rail = app.layout("id:sidebar")!;
  const collapse = app.layout("id:sidebar-collapse")!;
  const navDevice = app.layout("id:nav-device")!;
  const listWithRail = app.layout("id:list")!;
  expect(listWithRail.x).toBeGreaterThanOrEqual(rail.x + rail.width);
  expect(collapse.x + collapse.width / 2).toBe(navDevice.x + 28);
  expect(app.accessibility("id:sidebar")?.role).toBe("navigation");

  await app.press("id:sidebar-collapse");
  await app.waitFor("id:top-nav-capsule");
  await app.waitUntil(() => !app.shows("id:sidebar"));
  const listCollapsed = app.layout("id:list")!;
  expect(listCollapsed.x).toBeLessThan(listWithRail.x);

  await app.press("id:capsule-nav-settings");
  await app.waitFor("id:settings");

  await app.press("id:sidebar-expand");
  await app.waitFor("id:sidebar");
  await app.waitUntil(() => !app.shows("id:top-nav-capsule"));
  expect(app.accessibility("id:nav-settings")?.selected).toBe(true);
});

test("connected device sidebar footer is interactive only when away from device home", async () => {
  const { app } = await connected();
  await app.waitFor("id:sidebar-device");
  expect(app.accessibility("id:sidebar-device")?.role).toBeFalsy();

  await app.press("id:nav-settings");
  await app.waitFor("id:settings");
  expect(app.accessibility("id:sidebar-device")?.role).toBe("button");

  await app.press("id:sidebar-device");
  await app.waitFor("id:home");
  expect(app.accessibility("id:sidebar-device")?.role).toBeFalsy();
});

test("beside the sidebar, the header menu opens under its trigger and only the active tab's header shows", async () => {
  const world = createWorld();
  world.log = {
    rev: 1,
    total: 1,
    lines: [{ seq: 1, kind: "rx", atMs: 10, wallMs: 1700000000000, hex: "09ff0000", note: "Battery" }],
  };
  const app = await openApp({ locale: "zh", modules: stubs(world), platform: "linux", width: 680, height: 640 });
  await app.waitFor("text:EarFeel-i5");
  await app.press("id:device-" + I5_ADDRESS);
  await app.waitFor("id:home");
  expect(app.shows("id:switch-device-button")).toBe(true);
  await app.press("id:nav-settings");
  await app.waitFor("text:语言");
  await app.waitUntil(() => !app.shows("id:switch-device-button"));

  await app.press("id:nav-diagnostics");
  await app.waitFor("id:diag-open-log");
  await app.press("id:diag-open-log");
  await app.waitFor("id:log-more");
  await app.press("id:log-more");
  await app.waitFor("id:log-export");
  const trigger = app.layout("id:log-more")!;
  const item = app.layout("id:log-export")!;
  const inset = trigger.x + trigger.width - (item.x + item.width);
  expect(inset).toBeGreaterThanOrEqual(0);
  expect(inset).toBeLessThan(12);
  expect(item.y).toBeGreaterThanOrEqual(trigger.y);
});

test("compact bottom bar hides on pushed subpages and returns on back", async () => {
  const { app } = await startCompact();
  await app.waitFor("text:EarFeel-i5");
  await app.press("id:device-" + I5_ADDRESS);
  await app.waitFor("id:home");
  expect(app.shows("id:tab-bar")).toBe(true);
  await app.press("id:more-touch");
  await app.waitFor("id:sub-touch");
  await app.waitUntil(() => !app.shows("id:tab-bar"));
  await app.press("id:back");
  await app.waitFor("id:home");
  await app.waitFor("id:tab-bar");
});

test("on Android the app's floating bar switches tabs, keeps above the gesture bar and leaves on a push", async () => {
  const inset = { top: 30, left: 0, right: 0, bottom: 24 };
  const height = 800;
  const app = await openApp({ locale: "zh", modules: stubs(createWorld()), platform: "android", width: 400, height, safeArea: inset });
  await app.waitFor("id:list");
  expect(app.accessibility("id:tab-bar")?.role).toBe("tablist");
  const tab = app.layout("id:tab-settings")!;
  expect(tab.height).toBeGreaterThanOrEqual(48);
  expect(tab.y + tab.height).toBeLessThanOrEqual(height - inset.bottom - 12);
  const capsule = app.layout("id:glass-nav-bar-capsule")!;
  expect(tab.y - capsule.y).toBe(capsule.y + capsule.height - (tab.y + tab.height));

  await app.press("id:tab-settings >> role:tab");
  await app.waitFor("id:settings");
  await app.scroll("id:settings", 400);
  await app.press("id:settings-about");
  await app.waitFor("id:about-page");
  expect(app.shows("id:back")).toBe(true);
  await app.waitUntil(() => !app.shows("id:tab-bar"));
  await app.press("id:back");
  await app.waitFor("id:settings");
  await app.waitUntil(() => app.shows("id:tab-settings"));
});

test("narrow desktop window keeps switch-device and read-again directly in the compact device header", async () => {
  const world = createWorld();
  const app = await openApp({
    locale: "zh",
    modules: stubs(world),
    platform: "linux",
    width: 360,
    height: 640,
  });
  await app.waitFor("text:EarFeel-i5");
  await app.press("id:device-" + I5_ADDRESS);
  await app.waitFor("id:home");
  expect(app.shows("id:switch-device-button")).toBe(true);
  expect(app.shows("id:refresh-button")).toBe(true);
  await app.press("id:refresh-button");
  expect(await until(() => world.calls.refresh === 1)).toBe(true);
});

test("on Android the log header title stays clear of its trailing actions", async () => {
  const world = createWorld();
  world.log = {
    rev: 1,
    total: 1,
    lines: [{ seq: 1, kind: "rx", atMs: 10, wallMs: 1700000000000, hex: "09ff0000", note: "Battery" }],
  };
  const app = await openApp({
    locale: "zh",
    modules: stubs(world),
    platform: "android",
    width: 390,
    height: 800,
  });
  await app.waitFor("id:list");
  await app.press("id:tab-diagnostics >> role:tab");
  await app.waitFor("id:diag-open-log");
  await app.press("id:diag-open-log");
  await app.waitFor("id:log-copy");
  const title = app.layout("id:top-app-bar-title")!;
  const copy = app.layout("id:log-copy")!;
  expect(title.x + title.width).toBeLessThanOrEqual(copy.x);
});

test("switching devices from the device home opens the scan list and back returns", async () => {
  const { app } = await connected();
  await app.press("id:switch-device-button");
  await app.waitFor("id:devices");
  await app.press("id:back");
  await app.waitFor("id:home");
});

test("the quick panel shows the connected device's controls and hands the full app to the host", async () => {
  const world = createWorld();
  world.snapshot = { ...world.snapshot, ...world.connectTo, rev: 2 };
  const app = await panel(world);
  await app.waitFor("id:battery");
  for (const id of ["battery", "noise", "eq-preset", "game-mode"]) expect(app.shows(`id:${id}`)).toBe(true);
  expect(app.shows("id:sidebar")).toBe(false);
  expect(app.shows("id:tab-bar")).toBe(false);
  expect(app.shows("id:list")).toBe(false);

  const { write, done } = await pressHolding(app, world, "role:tab[通透]");
  expect(write.command).toEqual({ kind: "setNoiseMode", mode: "transparency" });
  write.resolve({ result: "confirmed" });
  await done;

  await app.press("id:panel-open-app");
  expect(app.host.posts().map((p) => p.name)).toEqual(["panel.openApp"]);
});

test("the quick panel clears the window blur as soon as it starts closing, then closes", async () => {
  const app = await panel(createWorld(), true);
  await app.waitFor("text:耳机未连接");
  await app.back();
  await app.waitUntil(() => app.host.posts().some((p) => p.name === "panel.close"));
  expect(app.host.posts().map((p) => p.name)).toEqual(["panel.unblur", "panel.close"]);
});

test("the quick panel clears the window blur immediately when global blur is off", async () => {
  const app = await panel(createWorld(), true, { blur: "off" });
  await app.waitFor("text:耳机未连接");
  await app.waitUntil(() => app.host.posts().some((p) => p.name === "panel.unblur"));
  await app.back();
  await app.waitUntil(() => app.host.posts().some((p) => p.name === "panel.close"));
  expect(app.host.posts().map((p) => p.name)).toEqual(["panel.unblur", "panel.close"]);
});

test("the quick panel without a window blur never asks to clear one", async () => {
  const app = await panel(createWorld());
  await app.waitFor("text:耳机未连接");
  await app.back();
  await app.waitUntil(() => app.host.posts().some((p) => p.name === "panel.close"));
  expect(app.host.posts().map((p) => p.name)).toEqual(["panel.close"]);
});

test("the quick panel without a connected device says so", async () => {
  const app = await panel(createWorld());
  await app.waitFor("text:耳机未连接");
  expect(app.shows("id:battery")).toBe(false);
  expect(app.shows("id:panel-open-app")).toBe(true);
});

test("the app opens on the device when a session is already running", async () => {
  const world = createWorld();
  world.snapshot = { ...world.snapshot, ...world.connectTo, rev: 2 };
  const { app } = await start(world);
  await app.waitFor("id:home");
  expect(app.shows("id:battery")).toBe(true);
  expect(world.calls.scan).toBe(0);
});

test("desktop stays running in the tray on window close while paired, and reopens on demand", async () => {
  const world = createWorld();
  world.snapshot = {
    ...world.snapshot,
    rev: 2,
    handoff: {
      name: "ThinkPad",
      id: "host-pc",
      peers: [{ id: "p-phone", name: "Xiaomi 14", online: true, holding: false }],
      headphone: { address: I5_ADDRESS, modelKey: "EARFREE_I5", heldHere: false },
      claiming: false,
    },
  };
  const { app } = await start(world);
  await app.waitFor("id:handoff-card");

  await app.window("main").pressClose();
  expect(app.quit()).toBe(false);
  expect(app.windowIds()).toEqual([]);

  await app.reopen();
  await app.waitFor("id:handoff-card");
  expect(app.windowIds()).toEqual(["main"]);
});

test("on a regular mobile window with collapsed capsule, pushed pages hide the centered title while keeping accessible name and back", async () => {
  const app = await openApp({
    locale: "zh",
    modules: stubs(createWorld()),
    platform: "android",
    width: 820,
    height: 640,
  });
  await app.waitFor("id:list");
  await app.press("id:sidebar-collapse");
  await app.waitFor("id:top-nav-capsule");
  await app.press("id:capsule-nav-settings");
  await app.waitFor("id:settings-about");
  await app.press("id:settings-about");
  await app.waitFor("id:about-page");
  expect(app.shows("id:top-nav-capsule")).toBe(true);
  expect(app.shows("text:关于")).toBe(false);
  expect(app.accessibility("id:screen-a11y-title")?.role).toBe("header");
  expect(app.accessibility("id:screen-a11y-title")?.label).toBe("关于");
  expect(app.shows("id:back")).toBe(true);

  await app.press("id:sidebar-expand");
  await app.waitFor("id:sidebar");
  await app.waitFor("text:关于");
  expect(app.shows("id:screen-a11y-title")).toBe(false);

  await app.press("id:back");
  await app.waitFor("id:settings");

  await app.press("id:sidebar-collapse");
  await app.waitFor("id:top-nav-capsule");
  await app.press("id:capsule-nav-diagnostics");
  await app.waitFor("id:diag-open-log");
  await app.press("id:diag-open-log");
  await app.waitFor("id:log");
  expect(app.shows("text:日志与报文")).toBe(false);
  expect(app.accessibility("id:screen-a11y-title")?.label).toBe("日志与报文");
  await app.press("id:back");
  await app.waitFor("id:diagnostics");
});
