import { expect, test } from "nsh/test";
import type { ValuesView } from "openrose";
import { createHarness } from "../../testing/helpers";
import { I5_ADDRESS, createWorld, i5Values, pressHolding, stubs, until } from "../../testing/world";

const { openApp, start, connected } = createHarness("../../App.tsx");

test("the list scans on first show and identifies the model of each device", async () => {
  const { app, world } = await start();
  await app.waitFor("id:list");
  expect(world.calls.scan).toBe(1);
  expect(app.shows("text:EarFeel-i5")).toBe(true);
  expect(app.shows("text:JBL Flip 6")).toBe(false);
  expect(app.shows("text:其他蓝牙设备 · 1")).toBe(true);
  await app.press("id:others-toggle");
  expect(app.accessibility("id:others-toggle")?.expanded).toBe(true);
  expect(app.shows("text:JBL Flip 6")).toBe(true);
  expect(app.shows("text:未识别")).toBe(true);
  expect(app.enabled("id:device-AA:BB:CC:DD:EE:FF")).toBe(false);
  expect(app.enabled("id:device-" + I5_ADDRESS)).toBe(true);
});

test("an empty scan explains what to do and offers a scan", async () => {
  const world = createWorld();
  world.found = [];
  const { app } = await start(world);
  await app.waitFor("id:list-empty");
  expect(app.shows("text:未发现 ROSE 耳机")).toBe(true);
  await app.press("id:scan-empty");
  await app.waitUntil(() => world.calls.scan === 2);
});

test("connecting opens the device home and hides transient phase once loaded", async () => {
  const { app, world } = await connected();
  expect(world.calls.connect).toEqual([I5_ADDRESS]);
  expect(app.shows("id:home-phase")).toBe(false);
  expect(app.shows("id:phase")).toBe(true);
  expect(app.shows("text:加载完成")).toBe(true);
  expect(app.shows("text:EarFeel-i5")).toBe(true);
});

test("the transient phase strip shows while connecting and responding, then leaves once loaded", async () => {
  const world = createWorld();
  world.connectTo = { link: "connected", address: I5_ADDRESS, modelKey: "EARFREE_I5", phase: "handshaking", values: {} };
  const { app } = await connected(world);
  expect(app.shows("id:home-phase")).toBe(true);
  expect(app.shows("id:home-phase >> text:连接中")).toBe(true);
  world.update({ phase: "responding", values: { firmware: i5Values.firmware } });
  await app.press("id:refresh-button");
  await app.waitFor("id:home-phase >> text:已连接");
  world.update({ phase: "loaded", values: i5Values });
  await app.press("id:refresh-button");
  await app.waitFor("id:home-phase", { state: "gone" });
  expect(app.shows("text:加载完成")).toBe(true);
  expect(world.calls.refresh).toBe(2);
});

test("home for the i5 is driven by its capabilities", async () => {
  const { app } = await connected();
  expect(app.shows("id:battery-left")).toBe(true);
  expect(app.shows("text:100%")).toBe(true);
  expect(app.shows("text:98%")).toBe(true);
  expect(app.shows("text:设备未提供")).toBe(true);
  for (const mode of ["降噪", "关闭", "通透", "风噪"]) expect(app.shows(`role:tab[${mode}]`)).toBe(true);
  expect(app.shows("id:level-ancLevel")).toBe(true);
  expect(app.shows("id:level-transparencyLevel")).toBe(false);
  for (const preset of ["流行", "Hi-Fi", "摇滚", "轻柔"]) expect(app.shows(`role:tab[${preset}]`)).toBe(true);
  expect(app.shows("id:eq-bands")).toBe(false);
  expect(app.shows("id:game-mode")).toBe(true);
  expect(app.shows("id:audio-mode")).toBe(true);
  expect(app.shows("id:multipoint")).toBe(true);
  expect(app.shows("id:coupling")).toBe(true);
  expect(app.shows("text:多点连接与音频模式联动")).toBe(true);
  expect(app.shows("text:固件 125")).toBe(true);
});

test("the level control follows the reported noise mode", async () => {
  const { app, world } = await connected();
  world.update({ values: { ...i5Values, noiseMode: "transparency" } });
  await app.press("id:refresh-button");
  await app.waitFor("id:level-transparencyLevel");
  expect(app.shows("id:level-ancLevel")).toBe(false);
});

test("home for a model with custom EQ shows its controls as live", async () => {
  const mk2Values: ValuesView = { noiseMode: "anc", ancLevel: 3, eqPreset: 0, customEq: [0, 2, -1, 0, 3, 1, 0, -2, 0, 1], gameMode: false };
  const world = createWorld();
  world.connectTo = {
    link: "connected",
    address: I5_ADDRESS,
    modelKey: "CERAMICS_MK2",
    phase: "loaded",
    values: mk2Values,
  };
  const { app } = await connected(world);
  expect(app.shows("text:CERAMICS-MK2")).toBe(true);
  expect(app.shows("id:eq-bands")).toBe(true);
  expect(app.count("label:/^第 \\d+ 段$/")).toBe(10);
  expect(app.accessibility("role:tab[自定义]")?.selected).toBe(false);
  world.update({ values: { ...mk2Values, eqPreset: 4 } });
  await app.press("id:refresh-button");
  expect(await until(() => app.accessibility("role:tab[自定义]")?.selected === true)).toBe(true);
  expect(app.shows("id:untested")).toBe(false);
  expect(app.shows("id:coupling")).toBe(false);
});

test("a dragged EQ band stays where it was let go while its write is in flight, then shows the report", async () => {
  const world = createWorld();
  world.connectTo = {
    link: "connected",
    address: I5_ADDRESS,
    modelKey: "CERAMICS_MK2",
    phase: "loaded",
    values: { noiseMode: "anc", ancLevel: 3, eqPreset: 0, customEq: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0], gameMode: false },
  };
  const { app } = await connected(world);
  const before = world.pendingSends.length;
  const drag = app.drag("label:第 1 段", { x: 0, y: -40 });
  expect(await until(() => world.pendingSends.length > before)).toBe(true);
  const write = world.pendingSends[before];
  expect(write.command.kind).toBe("setCustomEq");
  const target = (write.command as { gains: number[] }).gains[0];
  expect(target).toBeGreaterThan(0);
  expect(await until(() => app.shows("id:write-customEq-pending"))).toBe(true);
  expect(app.accessibility("label:第 1 段")?.value).toBe(String(target));
  write.resolve({ result: "unconfirmed" });
  await drag;
  expect(await until(() => app.accessibility("label:第 1 段")?.value === "0")).toBe(true);
  await app.waitFor("id:write-customEq-unconfirmed");
});

test("a write shows pending, keeps the reported value, then the session's outcome", async () => {
  const { app, world } = await connected();
  expect(app.accessibility("role:tab[降噪]")?.selected).toBe(true);
  const { write, done } = await pressHolding(app, world, "role:tab[通透]");
  expect(write.command).toEqual({ kind: "setNoiseMode", mode: "transparency" });
  expect(await until(() => app.shows("id:write-noiseMode-pending"))).toBe(true);
  expect(app.accessibility("id:write-noiseMode-pending")?.label).toBe("写入中…");
  expect(app.shows("text:写入中…")).toBe(false);
  expect(app.accessibility("role:tab[降噪]")?.selected).toBe(true);
  expect(app.accessibility("role:tab[通透]")?.selected).toBe(false);
  write.resolve({ result: "confirmed" });
  world.update({ values: { ...i5Values, noiseMode: "transparency" } });
  await done;
  await app.waitFor("id:write-noiseMode-confirmed");
  expect(app.accessibility("id:write-noiseMode-confirmed")?.label).toBe("设备已报告新值");
  expect(app.shows("text:设备已报告新值")).toBe(false);
  expect(app.shows("id:write-noiseMode-pending")).toBe(false);
  await app.press("id:refresh-button");
  await app.waitFor("id:level-transparencyLevel");
  expect(app.accessibility("role:tab[通透]")?.selected).toBe(true);
});

test("unreported values sit inside the preference row summary or dropdown placeholder", async () => {
  const world = createWorld();
  world.connectTo = {
    link: "connected",
    address: I5_ADDRESS,
    modelKey: "ASTROX",
    phase: "loaded",
    values: { firmware: { display: "200", number: 200 } },
  };
  const { app } = await connected(world);
  expect(app.shows("id:setting-eqPreset >> text:设备未报告此项")).toBe(true);
  expect(app.shows("id:game-mode >> text:降低延迟 · 设备未报告此项")).toBe(true);
  await app.press("id:more-sound");
  await app.waitFor("id:sub-sound");
  expect(app.shows("id:hearing-protection >> text:未报告")).toBe(true);
  expect(app.shows("id:setting-hearingProtection >> text:设备未报告此项")).toBe(false);
});

test("a mismatch and an unconfirmed write stay visible until dismissed", async () => {
  const { app, world } = await connected();
  let held = await pressHolding(app, world, "role:tab[关闭]");
  held.write.resolve({ result: "mismatch" });
  await held.done;
  await app.waitFor("id:write-noiseMode-mismatch");
  expect(app.shows("text:设备报告了不同的值")).toBe(true);
  expect(app.accessibility("role:tab[降噪]")?.selected).toBe(true);
  await app.press("label:关闭提示");
  await app.waitFor("id:write-noiseMode-mismatch", { state: "gone" });

  held = await pressHolding(app, world, "role:tab[风噪]");
  held.write.resolve({ result: "unconfirmed" });
  await held.done;
  await app.waitFor("id:write-noiseMode-unconfirmed");
  expect(app.shows("text:已写入，设备没有回报")).toBe(true);
});

test("a write that did not take offers a report once per setting", async () => {
  const { app, world } = await connected();
  let held = await pressHolding(app, world, "role:tab[关闭]");
  held.write.resolve({ result: "mismatch" });
  await held.done;
  await app.waitFor("id:report-noiseMode");
  expect(app.shows("text:这项设置可能还没适配好你的耳机。把这次的原始报文报告给我们？")).toBe(true);
  await app.press("id:report-noiseMode-send");
  await app.waitFor("text:已在浏览器打开反馈表单，提交后我们会尽快修复。");
  const url = app.openedUrls()[0] ?? "";
  expect(url.includes(`title=${encodeURIComponent("[EARFREE-i5] noiseMode: mismatch")}`)).toBe(true);
  expect(url.includes(`setting=${encodeURIComponent("noiseMode: mismatch")}`)).toBe(true);
  held = await pressHolding(app, world, "role:tab[风噪]");
  held.write.resolve({ result: "unconfirmed" });
  await held.done;
  await app.waitFor("id:write-noiseMode-unconfirmed");
  expect(app.shows("id:report-noiseMode")).toBe(false);
  held = await pressHolding(app, world, "id:game-mode");
  held.write.resolve({ result: "unconfirmed" });
  await held.done;
  await app.waitFor("id:report-gameMode");
});

test("a noise mode the earbuds keep while both are in the case says so and offers no report", async () => {
  const world = createWorld();
  const inCase = (percent: number) => ({ percent, charging: true, inCase: true, raw: percent });
  world.connectTo = { ...world.connectTo, values: { ...i5Values, battery: { left: inCase(80), right: inCase(81), case: null } } };
  const { app } = await connected(world);
  const held = await pressHolding(app, world, "role:tab[关闭]");
  held.write.resolve({ result: "mismatch" });
  await held.done;
  await app.waitFor("id:write-noiseMode-mismatch");
  expect(app.shows("text:耳机在充电盒里时不能切换降噪模式，取出后再试")).toBe(true);
  expect(app.shows("id:report-noiseMode")).toBe(false);
});

test("closing an offered outcome declines it, and a confirmed write offers nothing", async () => {
  const { app, world } = await connected();
  let held = await pressHolding(app, world, "role:tab[关闭]");
  held.write.resolve({ result: "confirmed" });
  await held.done;
  await app.waitFor("id:write-noiseMode-confirmed");
  expect(app.shows("id:report-noiseMode")).toBe(false);
  held = await pressHolding(app, world, "role:tab[风噪]");
  held.write.resolve({ result: "mismatch" });
  await held.done;
  await app.waitFor("id:report-noiseMode");
  await app.press("label:关闭提示");
  await app.waitFor("id:report-noiseMode", { state: "gone" });
  held = await pressHolding(app, world, "role:tab[通透]");
  held.write.resolve({ result: "mismatch" });
  await held.done;
  await app.waitFor("id:write-noiseMode-mismatch");
  expect(app.shows("id:report-noiseMode")).toBe(false);
  expect(app.openedUrls()).toEqual([]);
});

test("don't ask again turns the offer off, and settings turn it back on", async () => {
  const { app, world } = await connected();
  let held = await pressHolding(app, world, "role:tab[关闭]");
  held.write.resolve({ result: "mismatch" });
  await held.done;
  await app.press("id:report-noiseMode-never");
  await app.waitFor("id:report-noiseMode", { state: "gone" });
  held = await pressHolding(app, world, "id:game-mode");
  held.write.resolve({ result: "mismatch" });
  await held.done;
  await app.waitFor("id:write-gameMode-mismatch");
  expect(app.shows("id:report-gameMode")).toBe(false);

  await app.press("id:nav-settings");
  await app.waitFor("id:feedback");
  expect(app.accessibility("id:feedback-prompt")?.checked).toBe("false");
  expect(app.shows("text:不再提示；仍可在诊断页报告问题")).toBe(true);
  await app.press("id:feedback-prompt");
  expect(await until(() => app.accessibility("id:feedback-prompt")?.checked === "true")).toBe(true);
  await app.press("id:nav-device");
  await app.waitFor("id:home");
  held = await pressHolding(app, world, "id:game-mode");
  held.write.resolve({ result: "mismatch" });
  await held.done;
  await app.waitFor("id:report-gameMode");
});

test("a report the browser cannot open copies the link", async () => {
  const { app, world } = await connected();
  await app.failOpenUrls("https://github.com/*");
  const held = await pressHolding(app, world, "role:tab[关闭]");
  held.write.resolve({ result: "mismatch" });
  await held.done;
  await app.press("id:report-noiseMode-send");
  await app.waitFor("text:打不开浏览器，反馈链接已复制，粘贴到浏览器里打开即可。");
  expect(app.clipboard()).toBe(app.openedUrls()[0] ?? "");
});

test("a refusal says why nothing was written", async () => {
  const { app, world } = await connected();
  let held = await pressHolding(app, world, "role:tab[通透]");
  held.write.resolve({ result: "firmware", minFirmware: 304, currentFirmware: 125 });
  await held.done;
  await app.waitFor("text:需要固件 304，设备当前为 125");
  held = await pressHolding(app, world, "role:tab[风噪]");
  held.write.resolve({ result: "invalid", message: "value outside the model's options" });
  await held.done;
  await app.waitFor("text:没有写入: value outside the model's options");
  held = await pressHolding(app, world, "role:tab[关闭]");
  held.write.resolve({ result: "closed" });
  await held.done;
  await app.waitFor("text:连接已关闭，结果未知");
});

test("battery tells unavailable, invalid and zero apart", async () => {
  const world = createWorld();
  world.connectTo = {
    link: "connected",
    address: I5_ADDRESS,
    modelKey: "EARFREE_I5",
    phase: "loaded",
    values: {
      battery: {
        left: { percent: 0, charging: false, raw: 0 },
        right: { charging: false, raw: 101 },
        case: null,
      },
    },
  };
  const { app } = await connected(world);
  expect(app.shows("text:0%")).toBe(true);
  expect(app.shows("text:没有有效读数")).toBe(true);
  expect(app.shows("text:设备未提供")).toBe(true);
  expect(app.accessibility("id:battery-left")?.label).toBe("左耳 0% 电量低");
  expect(app.accessibility("id:battery-right")?.label).toBe("右耳 没有有效读数");
  expect(app.accessibility("id:battery-case")?.label).toBe("充电盒 设备未提供");
});

test("a lost link says so and can reconnect", async () => {
  const { app, world } = await connected();
  world.update({ link: "lost", error: "link closed", phase: "closed" });
  await app.press("id:refresh-button");
  await app.waitFor("id:link-lost");
  expect(app.shows("text:连接已断开")).toBe(true);
  expect(app.shows("text:已断开")).toBe(true);
  await app.press("id:reconnect");
  await app.waitUntil(() => world.calls.connect.length === 2);
});

test("a failed connect stays on the list with the reason", async () => {
  const world = createWorld();
  world.connectTo = { link: "failed", address: I5_ADDRESS, modelKey: "EARFREE_I5", error: "control service not found" };
  const { app } = await start(world);
  await app.waitFor("id:list");
  await app.press("id:device-" + I5_ADDRESS);
  await app.waitFor("id:connect-failed");
  expect(app.shows("text:control service not found")).toBe(true);
  expect(app.shows("id:devices")).toBe(true);
});

test("disconnecting from the end of the device home returns to the list", async () => {
  const { app, world } = await connected();
  expect(app.shows("id:hyperos-card")).toBe(false);
  await app.scroll("id:home", 2000);
  await app.press("id:disconnect");
  await app.waitFor("id:devices");
  expect(world.calls.disconnect).toBe(1);
});

test("on Android the device home reads again on a pull, and the header keeps only switch-device", async () => {
  const world = createWorld();
  const app = await openApp({ locale: "zh", modules: stubs(world), platform: "android", width: 400, height: 800 });
  await app.waitFor("text:EarFeel-i5");
  await app.press("id:device-" + I5_ADDRESS);
  await app.waitFor("id:home");
  expect(app.shows("id:switch-device-button")).toBe(true);
  expect(app.shows("id:refresh-button")).toBe(false);
  expect(app.shows("id:home-phase")).toBe(false);
  expect(app.shows("id:hyperos-card")).toBe(false);
  await app.drag("id:home", { y: 300 });
  await app.waitUntil(() => world.calls.refresh === 1);
});

test("with the module enabled, a standalone HyperOS integration card opens the page where 关闭 can stand for wind per device", async () => {
  const bare = createWorld();
  bare.update({ lsposed: false });
  const without = await openApp({ locale: "zh", modules: stubs(bare), platform: "android", width: 400, height: 800 });
  await without.waitFor("text:EarFeel-i5");
  await without.press("id:device-" + I5_ADDRESS);
  await without.waitFor("id:home");
  expect(without.shows("id:hyperos-card")).toBe(false);

  const world = createWorld();
  world.update({ lsposed: true });
  const app = await openApp({ locale: "zh", modules: stubs(world), platform: "android", width: 400, height: 800 });
  await app.waitFor("text:EarFeel-i5");
  await app.waitUntil(() => world.calls.offAsWind.length === 1);
  expect(world.calls.offAsWind[0]).toEqual([]);
  await app.press("id:device-" + I5_ADDRESS);
  await app.waitFor("id:home");
  await app.scroll("id:home", 2000);
  await app.waitFor("id:device-hyperos");
  await app.press("id:device-hyperos");
  await app.waitFor("id:sub-hyperos");
  expect(app.shows("text:「关闭」对应")).toBe(true);
  expect(app.accessibility("id:hyperos-off >> role:tab[关闭]")?.selected).toBe(true);
  await app.press("id:hyperos-off >> role:tab[风噪]");
  expect(await until(() => app.accessibility("id:hyperos-off >> role:tab[风噪]")?.selected === true)).toBe(true);
  expect(world.calls.offAsWind.at(-1)).toEqual([I5_ADDRESS.toUpperCase()]);
  expect(world.calls.send).toEqual([]);
  await app.press("id:hyperos-off >> role:tab[关闭]");
  await app.waitUntil(() => world.calls.offAsWind.at(-1)?.length === 0);
});

test("a model without wind has no HyperOS integration page", async () => {
  const world = createWorld();
  world.update({ lsposed: true });
  world.connectTo = { ...world.connectTo, modelKey: "BUDSFREE", values: { noiseMode: "anc" } };
  const app = await openApp({ locale: "zh", modules: stubs(world), platform: "android", width: 400, height: 800 });
  await app.waitFor("text:EarFeel-i5");
  await app.press("id:device-" + I5_ADDRESS);
  await app.waitFor("id:home");
  expect(app.shows("id:hyperos-card")).toBe(false);
});

test("where the battery saver freezes the app, the home guides the user to its battery settings until it is lifted", async () => {
  const desktop = await connected();
  expect(desktop.app.shows("id:background-guide")).toBe(false);
  await desktop.app.press("id:nav-settings");
  await desktop.app.waitFor("id:settings");
  expect(desktop.app.shows("id:background")).toBe(false);

  const world = createWorld();
  world.connectTo = { ...world.connectTo, batteryRestricted: true };
  const { app } = await connected(world);
  await app.waitFor("id:background-guide");
  world.batterySettingsAnswer = () => true;
  await app.press("id:background-open");
  expect(await until(() => world.calls.batterySettings === 1)).toBe(true);
  expect(app.shows("id:background-guide")).toBe(true);
  await app.press("id:nav-settings");
  await app.waitFor("id:background-settings");
  world.batterySettingsAnswer = () => false;
  await app.press("id:background-settings");
  await app.waitUntil(() => !app.shows("id:background-settings"));
  expect(world.calls.batterySettings).toBe(2);
  expect(app.shows("text:省电策略为无限制，通知会持续更新")).toBe(true);
  await app.press("id:nav-device");
  await app.waitFor("id:home");
  expect(app.shows("id:background-guide")).toBe(false);
});

test("the battery guide, once dismissed, stays away while settings keep the row", async () => {
  const world = createWorld();
  world.connectTo = { ...world.connectTo, batteryRestricted: true };
  const { app } = await connected(world);
  await app.waitFor("id:background-guide");
  await app.press("id:background-dismiss");
  await app.waitUntil(() => !app.shows("id:background-guide"));
  expect(app.storage().batteryGuideDismissed).toBe("1");

  const again = createWorld();
  again.connectTo = { ...again.connectTo, batteryRestricted: true };
  const reopened = await openApp({ locale: "zh",
    modules: stubs(again),
    platform: "linux",
    width: 820,
    height: 640,
    storage: { batteryGuideDismissed: "1" },
  });
  await reopened.waitFor("text:EarFeel-i5");
  await reopened.press("id:device-" + I5_ADDRESS);
  await reopened.waitFor("id:home");
  expect(reopened.shows("id:background-guide")).toBe(false);
  await reopened.press("id:nav-settings");
  await reopened.waitFor("id:background-settings");
});
