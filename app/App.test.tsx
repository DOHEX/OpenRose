import { expect, open, test } from "nsh/test";
import type { ValuesView } from "openrose";
import { I5_ADDRESS, createWorld, i5Values, logLine, pressHolding, pressHoldingRemote, stubs, until, type World } from "./testing/world";

async function start(world: World = createWorld()) {
  const app = await open("./App.tsx", { locale: "zh", modules: stubs(world), platform: "linux", width: 820, height: 640 });
  return { app, world };
}

async function startCompact(world: World = createWorld()) {
  const app = await open("./App.tsx", { locale: "zh", modules: stubs(world), platform: "linux", width: 460, height: 800 });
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

test("connecting opens the device home with the phase", async () => {
  const { app, world } = await connected();
  expect(world.calls.connect).toEqual([I5_ADDRESS]);
  expect(app.shows("id:phase")).toBe(true);
  expect(app.shows("text:加载完成")).toBe(true);
  expect(app.shows("text:EarFeel-i5")).toBe(true);
});

test("the phase indicator follows connecting, connected and loaded", async () => {
  const world = createWorld();
  world.connectTo = { link: "connected", address: I5_ADDRESS, modelKey: "EARFREE_I5", phase: "handshaking", values: {} };
  const { app } = await connected(world);
  expect(app.shows("text:连接中")).toBe(true);
  world.update({ phase: "responding", values: { firmware: i5Values.firmware } });
  await app.press("id:refresh-button");
  await app.waitFor("text:已连接");
  world.update({ phase: "loaded", values: i5Values });
  await app.press("id:refresh-button");
  await app.waitFor("text:加载完成");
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
  expect(app.shows("text:写入中…")).toBe(true);
  expect(app.accessibility("role:tab[降噪]")?.selected).toBe(true);
  expect(app.accessibility("role:tab[通透]")?.selected).toBe(false);
  write.resolve({ result: "confirmed" });
  world.update({ values: { ...i5Values, noiseMode: "transparency" } });
  await done;
  await app.waitFor("id:write-noiseMode-confirmed");
  expect(app.shows("text:设备已报告新值")).toBe(true);
  expect(app.shows("id:write-noiseMode-pending")).toBe(false);
  await app.press("id:refresh-button");
  await app.waitFor("id:level-transparencyLevel");
  expect(app.accessibility("role:tab[通透]")?.selected).toBe(true);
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

test("more settings: touch slots, prompt volume, ear detection, the ANC cycle and find device", async () => {
  const { app, world } = await connected();
  expect(app.shows("id:more-card")).toBe(true);
  await app.press("id:more-touch");
  await app.waitFor("id:sub-touch");
  expect(app.shows("id:slot-left-single")).toBe(true);
  expect(app.count("id:touch >> role:button")).toBe(8);
  expect(app.shows("id:cycle-anc")).toBe(true);
  await app.press("id:back");
  await app.waitFor("id:home");

  await app.press("id:more-sound");
  await app.waitFor("id:sub-sound");
  expect(app.shows("id:prompt-volume")).toBe(true);
  await app.press("id:back");
  await app.waitFor("id:home");

  await app.press("id:more-wear");
  await app.waitFor("id:sub-wear");
  expect(app.shows("id:toggle-setEarDetection")).toBe(true);
  const held = await pressHolding(app, world, "id:toggle-setEarDetection");
  expect(held.write.command).toEqual({ kind: "setEarDetection", enabled: false });
  expect(await until(() => app.shows("id:write-earDetection-pending"))).toBe(true);
  held.write.resolve({ result: "unconfirmed" });
  await held.done;
  await app.press("id:back");
  await app.waitFor("id:home");

  await app.press("id:more-find");
  await app.waitFor("id:sub-find");
  expect(app.shows("id:find")).toBe(true);
});

test("spatial audio offers head tracking and content only where the family encodes them", async () => {
  for (const [modelKey, tuning] of [
    ["SPORTFREE", false],
    ["ASTROX", true],
  ] as const) {
    const world = createWorld();
    world.connectTo = { link: "connected", address: I5_ADDRESS, modelKey, phase: "loaded", values: { spatialAudio: true } };
    const { app } = await connected(world);
    await app.press("id:more-sound");
    await app.waitFor("id:sub-sound");
    expect(app.shows("id:spatial")).toBe(true);
    expect(app.shows("id:spatial-mode")).toBe(tuning);
    expect(app.shows("id:spatial-content")).toBe(tuning);
  }
});

test("gain level and hearing protection are written like any other level", async () => {
  const world = createWorld();
  world.connectTo = {
    link: "connected",
    address: I5_ADDRESS,
    modelKey: "ASTROX",
    phase: "loaded",
    values: { firmware: { display: "200", number: 200 }, gainLevel: 0, hearingProtection: 0 },
  };
  const { app } = await connected(world);
  await app.press("id:more-sound");
  await app.waitFor("id:sub-sound");
  expect(app.accessibility("id:gain-level >> role:tab[1]")?.selected).toBe(true);
  const gain = await pressHolding(app, world, "id:gain-level >> role:tab[3]");
  expect(gain.write.command).toEqual({ kind: "setGainLevel", value: 2 });
  gain.write.resolve({ result: "confirmed" });
  await gain.done;
  await app.press("id:hearing-protection");
  const protection = await pressHolding(app, world, "role:menuitem[4]");
  expect(protection.write.command).toEqual({ kind: "setHearingProtection", value: 4 });
  protection.write.resolve({ result: "confirmed" });
  await protection.done;
});

test("tap control binds only the double and triple taps", async () => {
  const world = createWorld();
  world.connectTo = { link: "connected", address: I5_ADDRESS, modelKey: "ASTROX", phase: "loaded", values: {} };
  const { app } = await connected(world);
  await app.press("id:more-touch");
  await app.waitFor("id:tap");
  expect(app.count("id:tap >> role:button")).toBe(4);
  expect(app.shows("id:tap >> id:slot-left-double")).toBe(true);
  expect(app.shows("id:tap >> id:slot-left-single")).toBe(false);
  expect(app.shows("id:tap >> id:slot-right-long")).toBe(false);
});

test("the bass boost preset goes out as bass boost at its current level", async () => {
  const world = createWorld();
  world.connectTo = {
    link: "connected",
    address: I5_ADDRESS,
    modelKey: "OPENFEEL_MK2",
    phase: "loaded",
    values: { eqPreset: 4, bassBoost: 2 },
  };
  const { app } = await connected(world);
  const held = await pressHolding(app, world, "id:eq-preset >> role:tab[等响低音增强]");
  expect(held.write.command).toEqual({ kind: "setBassBoost", value: 2 });
  held.write.resolve({ result: "confirmed" });
  await held.done;
});

test("find device asks before ringing, then shows what the device reports instead of a write outcome", async () => {
  const { app, world } = await connected();
  await app.press("id:more-find");
  await app.waitFor("id:find");
  app.onDialog(() => "开始响铃");
  const held = await pressHolding(app, world, "id:find-left");
  expect(held.write.command).toEqual({ kind: "findDevice", target: "left" });
  expect(app.dialogs()[0]?.title).toBe("让耳机响铃？");
  world.update({ values: { ...i5Values, findLeft: true } });
  held.write.resolve({ result: "written" });
  await held.done;
  await app.waitFor("id:ringing");
  expect(app.shows("id:write-findDevice-pending")).toBe(false);
  expect(app.shows("id:write-findDevice-written")).toBe(false);
  expect(app.shows("id:report-findDevice")).toBe(false);
});

test("a headset has one ring button, which sends what RoseLink's sends", async () => {
  const world = createWorld();
  world.connectTo = { ...world.connectTo, modelKey: "HEADFREE" };
  const { app } = await connected(world);
  await app.press("id:more-find");
  await app.waitFor("id:find");
  expect(app.shows("id:find-left >> text:开始响铃")).toBe(true);
  expect(app.shows("id:find-right")).toBe(false);
  expect(app.shows("id:find-both")).toBe(false);
  expect(app.shows("id:find-stop")).toBe(true);
  app.onDialog(() => "开始响铃");
  const held = await pressHolding(app, world, "id:find-left");
  expect(held.write.command).toEqual({ kind: "findDevice", target: "left" });
  world.update({ values: { ...i5Values, findLeft: true } });
  held.write.resolve({ result: "written" });
  await held.done;
  await app.waitFor("id:ringing");
});

test("diagnostics: a problem report with the session's log, and the pushed log page with decoded summaries", async () => {
  const world = createWorld();
  world.log = {
    rev: 2,
    total: 4,
    lines: [
      logLine(4, "undecoded", "0901020304", "unknown record, key 0901"),
      logLine(3, "rx", "09ff00000101011100000164620000ffe2", "Battery L:100% R:98%"),
      logLine(2, "tx", "08ee000000010a0002", "Handshake"),
      logLine(1, "link", "", "Connecting EARFREE-i5 (D1:02:03:04:14:87)", { atMs: 0, sessionStart: true }),
    ],
  };
  const { app } = await connected(world);
  await app.press("id:nav-diagnostics");
  await app.waitFor("id:diagnostics");
  expect(app.shows("text:EARFREE-i5")).toBe(true);
  expect(app.shows("id:diag-log-card")).toBe(true);
  expect(app.shows("text:共 4 条")).toBe(true);
  expect(app.shows("text:未解码 1 条")).toBe(true);
  expect(app.shows("id:report")).toBe(true);
  await app.press("id:diag-report");
  await app.waitFor("text:已在浏览器打开反馈表单，提交后我们会尽快修复。");
  const url = app.openedUrls()[0] ?? "";
  expect(url.startsWith("https://github.com/DOHEX/OpenRose/issues/new?template=device-problem.yml&")).toBe(true);
  expect(url.includes(`model=${encodeURIComponent("EARFREE-i5 (EARFREE_I5)")}`)).toBe(true);
  expect(url.includes("firmware=125")).toBe(true);
  expect(url.includes("09ff00000101011100000164620000ffe2")).toBe(true);
  expect(url.includes("setting=")).toBe(false);

  await app.press("id:diag-open-log");
  await app.waitFor("id:log");
  expect(app.shows("text:共 4 条，未解码 1 条")).toBe(true);
  expect(app.shows("text:Battery L:100% R:98%")).toBe(true);
  expect(app.shows("text:09 ff 00 00 01 01 01 11 00 00 01 64 62 00 00 ff e2")).toBe(true);

  await app.press("id:log-undecoded-pill");
  expect(app.shows("text:09 01 02 03 04")).toBe(true);
  expect(app.shows("text:Battery L:100% R:98%")).toBe(false);
  await app.press("id:log-undecoded-pill");
  expect(app.shows("text:Battery L:100% R:98%")).toBe(true);

  await app.press("id:log-3");
  await app.waitFor("id:log-detail-3");
  expect(app.shows("text:17 字节")).toBe(true);
  expect(app.shows("id:log-copy-hex-3")).toBe(true);
  expect(app.shows("id:log-copy-line-3")).toBe(true);

  await app.press("id:log-1");
  await app.waitFor("id:log-detail-1");
  expect(app.shows("id:log-detail-3")).toBe(false);
  expect(app.shows("id:log-copy-hex-1")).toBe(false);
  expect(app.shows("id:log-copy-line-1")).toBe(true);
});

test("diagnostics log supports search, pause, type filter, sort order, and clearing", async () => {
  const world = createWorld();
  world.log = {
    rev: 2,
    total: 3,
    lines: [
      logLine(3, "rx", "09ff0001", "NoiseMode(Anc)"),
      logLine(2, "tx", "08ee0001", "SetNoiseMode(Anc)"),
      logLine(1, "handoff", "", "Switched here from Xiaomi 14", { atMs: null }),
    ],
  };
  const { app } = await connected(world);
  await app.press("id:nav-diagnostics");
  await app.waitFor("id:diag-open-log");
  await app.press("id:diag-open-log");
  await app.waitFor("id:log");

  await app.type("id:log-search", "09 ff");
  expect(app.shows("text:NoiseMode(Anc)")).toBe(true);
  expect(app.shows("text:SetNoiseMode(Anc)")).toBe(false);
  await app.type("id:log-search", "no-such-match");
  await app.waitFor("id:log-no-match");
  await app.press("id:log-reset-filter");
  await app.waitFor("text:SetNoiseMode(Anc)");

  await app.press("id:log-filter");
  await app.press("流转 (1)");
  expect(app.shows("text:Switched here from Xiaomi 14")).toBe(true);
  expect(app.shows("text:NoiseMode(Anc)")).toBe(false);
  await app.press("id:log-filter");
  await app.press("全部 (3)");
  expect(app.shows("text:NoiseMode(Anc)")).toBe(true);

  await app.press("id:log-pause");
  await app.waitFor("id:log-paused-banner");
  await app.press("id:log-resume-banner");
  expect(app.shows("id:log-paused-banner")).toBe(false);

  await app.press("id:log-sort");
  expect(app.shows("text:最旧在前")).toBe(true);
  await app.press("id:log-sort");
  expect(app.shows("text:最新在前")).toBe(true);

  await app.press("id:log-clear");
  await app.waitUntil(() => world.calls.clearLog === 1);
  await app.waitFor("id:log-empty");
});

test("diagnostics reconnects over the transport picked, and the raw log keeps each try", async () => {
  const world = createWorld();
  const slow = "GATT failed after 20000 ms: timed out: LE connect (20 s) (audio link down: GATT first)";
  world.connectTo = { ...world.connectTo, transports: ["gatt", "spp"] };
  world.log = { rev: 2, total: 1, lines: [logLine(1, "link", "", slow)] };
  const { app } = await connected(world);
  world.update({ link: "failed", phase: null, values: {}, error: "timed out: LE connect (20 s)" });
  await app.press("id:refresh-button");
  await app.waitFor("id:link-lost");
  await app.press("id:nav-diagnostics");
  await app.waitFor("id:diag-reconnect");
  expect(app.shows("id:diag-reconnect-gatt >> text:用 BLE 重连")).toBe(true);
  await app.press("id:diag-reconnect-spp");
  await app.waitUntil(() => world.calls.reconnect.length === 1);
  expect(world.calls.reconnect).toEqual([[I5_ADDRESS, "spp"]]);
  await app.press("id:diag-open-log");
  await app.waitFor("id:log");
  expect(app.shows(`text:${slow}`)).toBe(true);
});

test("diagnostics offers no reconnect over SPP where the device has only BLE", async () => {
  const world = createWorld();
  world.connectTo = { ...world.connectTo, transports: ["gatt"] };
  const { app } = await connected(world);
  await app.press("id:nav-diagnostics");
  await app.waitFor("id:diag-reconnect");
  expect(app.shows("id:diag-reconnect-gatt")).toBe(true);
  expect(app.shows("id:diag-reconnect-spp")).toBe(false);
});

test("diagnostics exports the raw log to a picked file on desktops", async () => {
  const world = createWorld();
  world.log = {
    rev: 2,
    total: 2,
    lines: [
      logLine(2, "rx", "09ff0000"),
      logLine(1, "tx", "08ee0000"),
    ],
  };
  const saved: { path: string; content: string }[] = [];
  const app = await open("./App.tsx", {
    locale: "zh",
    platform: "linux",
    width: 820,
    height: 640,
    modules: {
      ...stubs(world),
      "nsh/desktop": {
        "FileDialog.saveFile": () => "/tmp/openrose-test.txt",
      },
      "fs/promises": {
        writeFile: (path: string, content: string) => {
          saved.push({ path, content });
        },
      },
    },
  });
  await app.waitFor("text:EarFeel-i5");
  await app.press("id:device-" + I5_ADDRESS);
  await app.waitFor("id:home");
  await app.press("id:nav-diagnostics");
  await app.waitFor("id:diagnostics");
  await app.press("id:diag-open-log");
  await app.waitFor("id:log-export");
  expect(app.shows("id:log-share")).toBe(false);
  await app.press("id:log-export");
  await app.waitUntil(() => saved.length === 1);
  expect(saved[0]!.path).toBe("/tmp/openrose-test.txt");
  expect(saved[0]!.content.indexOf("08ee0000")).toBeLessThan(saved[0]!.content.indexOf("09ff0000"));
  await app.waitFor("text:已导出");
});

test("diagnostics shares the raw log through the system share sheet on mobile", async () => {
  const world = createWorld();
  world.log = {
    rev: 2,
    total: 2,
    lines: [
      logLine(2, "rx", "09ff0000"),
      logLine(1, "tx", "08ee0000"),
    ],
  };
  const shared: { title?: string | null; text?: string | null }[] = [];
  const app = await open("./App.tsx", {
    locale: "zh",
    platform: "android",
    width: 400,
    height: 800,
    modules: {
      ...stubs(world),
      "nsh-extra": {
        "Share.available": () => true,
        "Share.show": (content: { title?: string | null; text?: string | null }) => {
          shared.push(content);
          return { action: "shared", target: null };
        },
      },
    },
  });
  await app.waitFor("text:EarFeel-i5");
  await app.press("id:device-" + I5_ADDRESS);
  await app.waitFor("id:home");
  await app.press("id:tab-diagnostics >> role:tab");
  await app.waitFor("id:diagnostics");
  await app.press("id:diag-open-log");
  await app.waitFor("id:log-share");
  expect(app.shows("id:log-export")).toBe(false);
  await app.press("id:log-share");
  await app.waitUntil(() => shared.length === 1);
  expect(shared[0]!.text?.includes("08ee0000")).toBe(true);
  expect(shared[0]!.text?.includes("09ff0000")).toBe(true);
});

test("diagnostics stays reachable before connecting with the empty device card and the log entry", async () => {
  const world = createWorld();
  world.log = {
    rev: 2,
    total: 1,
    lines: [logLine(1, "handoff", "", "Switched to Xiaomi 14", { atMs: null })],
  };
  const { app } = await start(world);
  await app.waitFor("id:list");
  await app.press("id:nav-diagnostics");
  await app.waitFor("id:diagnostics-empty");
  expect(app.shows("text:未连接设备")).toBe(true);
  expect(app.shows("id:diag-log-card")).toBe(true);
  expect(app.shows("text:Switched to Xiaomi 14")).toBe(true);
  await app.press("id:diag-open-log");
  await app.waitFor("id:log");
  expect(app.shows("text:Switched to Xiaomi 14")).toBe(true);
  await app.press("label:返回");
  await app.waitFor("id:diagnostics-empty");
  await app.press("id:diag-go-device");
  await app.waitFor("id:devices");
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
  expect(app.shows("id:device-menu-button")).toBe(false);
  await app.scroll("id:home", 2000);
  await app.press("id:disconnect");
  await app.waitFor("id:devices");
  expect(world.calls.disconnect).toBe(1);
});

test("on Android the device home reads again on a pull, and the header has no read-again button", async () => {
  const world = createWorld();
  const app = await open("./App.tsx", { locale: "zh", modules: stubs(world), platform: "android", width: 400, height: 800 });
  await app.waitFor("text:EarFeel-i5");
  await app.press("id:device-" + I5_ADDRESS);
  await app.waitFor("id:home");
  expect(app.shows("id:refresh-button")).toBe(false);
  expect(app.shows("id:device-menu-button")).toBe(false);
  await app.drag("id:home", { y: 300 });
  await app.waitUntil(() => world.calls.refresh === 1);
});

test("with the module enabled, the device menu opens HyperOS integration, where 关闭 can stand for wind per device", async () => {
  const bare = createWorld();
  bare.update({ lsposed: false });
  const without = await open("./App.tsx", { locale: "zh", modules: stubs(bare), platform: "android", width: 400, height: 800 });
  await without.waitFor("text:EarFeel-i5");
  await without.press("id:device-" + I5_ADDRESS);
  await without.waitFor("id:home");
  expect(without.shows("id:device-menu-button")).toBe(false);

  const world = createWorld();
  world.update({ lsposed: true });
  const app = await open("./App.tsx", { locale: "zh", modules: stubs(world), platform: "android", width: 400, height: 800 });
  await app.waitFor("text:EarFeel-i5");
  await app.waitUntil(() => world.calls.offAsWind.length === 1);
  expect(world.calls.offAsWind[0]).toEqual([]);
  await app.press("id:device-" + I5_ADDRESS);
  await app.waitFor("id:home");
  await app.press("id:device-menu-button");
  await app.press("id:menu-hyperos");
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
  const app = await open("./App.tsx", { locale: "zh", modules: stubs(world), platform: "android", width: 400, height: 800 });
  await app.waitFor("text:EarFeel-i5");
  await app.press("id:device-" + I5_ADDRESS);
  await app.waitFor("id:home");
  expect(app.shows("id:device-menu-button")).toBe(false);
});

test("the language setting switches to English and back, and the notifications follow", async () => {
  const { app, world } = await start();
  await app.waitFor("id:list");
  await app.press("id:nav-settings");
  await app.waitFor("id:settings");
  await app.press("id:language-choice >> role:button");
  await app.press("role:menuitem[English]");
  await app.waitFor("text:Language");
  expect(app.shows("text:About")).toBe(true);
  await app.press("id:nav-device");
  await app.waitFor("text:Nearby devices");
  expect(app.shows("text:Other Bluetooth devices · 1")).toBe(true);
  await app.press("id:nav-settings");
  await app.press("id:language-choice >> role:button");
  await app.press("role:menuitem[简体中文]");
  await app.waitFor("text:语言");
  expect(world.calls.language).toEqual(["zh", "en", "zh"]);
});

test("the language follows the system on first run, and again once picked back", async () => {
  const world = createWorld();
  const app = await open("./App.tsx", {
    locale: "ja-JP",
    modules: stubs(world),
    platform: "linux",
    width: 820,
    height: 640,
    localeSettings: { languages: ["zh-Hans-CN", "en-US"] },
  });
  await app.waitFor("id:list");
  await app.press("id:nav-settings");
  await app.waitFor("text:语言");
  expect(app.shows("text:跟随系统")).toBe(true);
  await app.press("id:language-choice >> role:button");
  await app.press("role:menuitem[English]");
  await app.waitFor("text:Language");
  await app.setLocaleSettings({ languages: ["ja-JP"] });
  await app.press("id:language-choice >> role:button");
  await app.press("role:menuitem[System]");
  await app.waitFor("text:System");
  await app.setLocaleSettings({ languages: ["zh-TW"] });
  await app.waitFor("text:语言");
  expect(world.calls.language).toEqual(["zh", "en", "zh"]);
});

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
  const app = await open("./App.tsx", { locale: "zh", modules: stubs(createWorld()), platform: "android", width, height: 420, safeArea: inset });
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

test("the connection notification switch shows in settings only where the platform has one, and follows the system's answer", async () => {
  const desktop = await connected();
  await desktop.app.press("id:nav-settings");
  await desktop.app.waitFor("id:settings");
  expect(desktop.app.shows("id:companion")).toBe(false);

  const world = createWorld();
  world.connectTo = { ...world.connectTo, companion: false };
  const { app } = await connected(world);
  await app.press("id:nav-settings");
  await app.waitFor("id:companion");
  expect(app.accessibility("id:companion")?.checked).toBe("false");
  await app.press("id:companion");
  expect(await until(() => app.accessibility("id:companion")?.checked === "true")).toBe(true);
  expect(world.calls.companion).toEqual([true]);

  await app.press("id:companion");
  expect(await until(() => app.accessibility("id:companion")?.checked === "false")).toBe(true);
  world.companionAnswer = () => false;
  await app.press("id:companion");
  expect(await until(() => world.calls.companion.length === 3)).toBe(true);
  expect(app.accessibility("id:companion")?.checked).toBe("false");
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
  const reopened = await open("./App.tsx", { locale: "zh",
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
  world.update({ lsposed: true });
  const { app } = await connected(world);
  await app.press("id:device-menu-button");
  await app.waitFor("id:menu-hyperos");
  const trigger = app.layout("id:device-menu-button")!;
  const item = app.layout("id:menu-hyperos")!;
  const inset = trigger.x + trigger.width - (item.x + item.width);
  expect(inset).toBeGreaterThanOrEqual(0);
  expect(inset).toBeLessThan(12);
  expect(item.y).toBeGreaterThanOrEqual(trigger.y);
  await app.press("id:menu-hyperos");
  await app.waitFor("id:sub-hyperos");
  await app.back();
  await app.waitFor("id:device-menu-button");
  await app.press("id:nav-settings");
  await app.waitFor("text:语言");
  await app.waitUntil(() => !app.shows("id:device-menu-button"));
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
  const app = await open("./App.tsx", { locale: "zh", modules: stubs(createWorld()), platform: "android", width: 400, height, safeArea: inset });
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

test("the color mode overrides the system's appearance at once, and the choice outlives a restart", async () => {
  const { app } = await start();
  await app.press("id:nav-settings");
  await app.waitFor("id:appearance");
  expect(app.shows("id:tab-bar-style")).toBe(true);
  expect(app.shows("id:appearance-blur")).toBe(false);
  const light = app.viewStyle("id:settings-language")!.backgroundColor;

  await app.press("role:tab[深色]");
  await app.waitUntil(() => app.viewStyle("id:settings-language")!.backgroundColor !== light);
  const dark = app.viewStyle("id:settings-language")!.backgroundColor;
  expect(app.storage().colorMode).toBe("dark");

  await app.press("role:tab[跟随系统]");
  await app.waitUntil(() => app.viewStyle("id:settings-language")!.backgroundColor === light);
  expect(app.storage().colorMode).toBe("system");

  const reopened = await open("./App.tsx", { locale: "zh",
    modules: stubs(createWorld()),
    platform: "linux",
    width: 820,
    height: 640,
    storage: { colorMode: "dark" },
  });
  await reopened.press("id:nav-settings");
  await reopened.waitFor("id:appearance");
  await reopened.waitUntil(() => reopened.viewStyle("id:settings-language")!.backgroundColor === dark);
});

test("on Android the tab bar style switches between the floating capsule and the docked strip, and is kept", async () => {
  const phone = { platform: "android" as const, width: 400, height: 800 };
  const app = await open("./App.tsx", { locale: "zh", modules: stubs(createWorld()), ...phone });
  await app.waitFor("id:list");
  expect(app.viewStyle("id:glass-nav-bar-capsule")!.cornerRadii).toBeTruthy();
  await app.press("id:tab-settings >> role:tab");
  await app.waitFor("id:tab-bar-style");
  expect(app.shows("id:appearance-blur")).toBe(false);

  await app.press("role:tab[贴底]");
  await app.waitUntil(() => app.viewStyle("id:glass-nav-bar-capsule")!.cornerRadii == null);
  expect(app.shows("id:tab-bar")).toBe(true);
  expect(app.storage().tabBarStyle).toBe("docked");
  const bar = app.layout("id:tab-bar")!;
  expect(bar.y + bar.height).toBe(phone.height);
  expect(Math.abs(app.layout("id:tab-settings")!.width - bar.width / 3)).toBeLessThan(1);
  expect(app.layout("id:tab-settings")!.height).toBeGreaterThanOrEqual(64);

  const reopened = await open("./App.tsx", { locale: "zh", modules: stubs(createWorld()), ...phone, storage: { tabBarStyle: "docked" } });
  await reopened.waitFor("id:list");
  await reopened.waitFor("id:tab-bar");
  expect(reopened.viewStyle("id:glass-nav-bar-capsule")!.cornerRadii).toBeFalsy();
});

test("on Android 13 and later the global blur switch toggles frosted glass across bars regardless of tab bar style, and is kept", async () => {
  const android13 = { platform: { name: "android", os: "android", version: "33", idiom: "phone", desktop: false } };
  const phone = { platform: "android" as const, width: 400, height: 800 };
  const app = await open("./App.tsx", { locale: "zh", modules: { ...stubs(createWorld()), nsh: android13 }, ...phone });
  await app.waitFor("id:list");
  const glassCapsule = app.viewStyle("id:glass-nav-bar-capsule")!.backgroundColor;
  await app.press("id:tab-settings >> role:tab");
  await app.waitFor("id:appearance-blur");

  await app.press("id:appearance-blur-switch");
  await app.waitUntil(() => app.viewStyle("id:glass-nav-bar-capsule")!.backgroundColor !== glassCapsule);
  expect(app.storage().blur).toBe("off");
  const opaque = app.viewStyle("id:glass-nav-bar-capsule")!.backgroundColor;

  await app.press("role:tab[贴底]");
  await app.waitUntil(() => app.viewStyle("id:glass-nav-bar-capsule")!.cornerRadii == null);
  expect(app.shows("id:appearance-blur")).toBe(true);

  await app.press("role:tab[悬浮]");
  await app.waitFor("id:appearance-blur");

  const reopened = await open("./App.tsx", { locale: "zh",
    modules: { ...stubs(createWorld()), nsh: android13 },
    ...phone,
    storage: { blur: "off" },
  });
  await reopened.waitFor("id:list");
  await reopened.waitUntil(() => reopened.viewStyle("id:glass-nav-bar-capsule")!.backgroundColor === opaque);
});

test("iOS and macOS expose global blur control, while compact Linux hides blur and keeps tab bar style", async () => {
  const ios = await open("./App.tsx", {
    locale: "zh",
    modules: stubs(createWorld()),
    platform: "ios",
    width: 390,
    height: 844,
    safeArea: { top: 47, left: 0, right: 0, bottom: 34 },
  });
  await ios.waitFor("id:list");
  expect(ios.accessibility("id:tab-bar")?.role).toBe("tablist");
  expect(ios.viewStyle("id:glass-nav-bar-capsule")!.cornerRadii).toBeTruthy();
  await ios.press("id:tab-settings >> role:tab");
  await ios.waitFor("id:tab-bar-style");
  expect(ios.shows("id:appearance-blur")).toBe(true);

  const macos = await open("./App.tsx", {
    locale: "zh",
    modules: stubs(createWorld()),
    platform: "macos",
    width: 820,
    height: 640,
  });
  await macos.waitFor("id:list");
  const floatingRailWidth = macos.layout("id:sidebar")!.width;
  await macos.press("id:nav-settings");
  await macos.waitFor("id:appearance-blur");
  await macos.press("id:appearance-blur-switch");
  await macos.waitUntil(() => macos.layout("id:sidebar")!.width !== floatingRailWidth);
  expect(macos.storage().blur).toBe("off");

  const { app } = await startCompact();
  await app.waitFor("id:list");
  await app.press("id:tab-settings >> role:tab");
  await app.waitFor("id:tab-bar-style");
  expect(app.shows("id:appearance-blur")).toBe(false);
  await app.press("role:tab[贴底]");
  await app.waitUntil(() => app.viewStyle("id:glass-nav-bar-capsule")!.cornerRadii == null);
  const bar = app.layout("id:tab-bar")!;
  expect(Math.abs(app.layout("id:tab-settings")!.width - bar.width / 3)).toBeLessThan(1);
});

test("narrow desktop window moves read-again into the device overflow menu to keep the title readable", async () => {
  const world = createWorld();
  const app = await open("./App.tsx", {
    locale: "zh",
    modules: stubs(world),
    platform: "linux",
    width: 360,
    height: 640,
  });
  await app.waitFor("text:EarFeel-i5");
  await app.press("id:device-" + I5_ADDRESS);
  await app.waitFor("id:home");
  expect(app.shows("id:device-menu-button")).toBe(true);
  await app.press("id:device-menu-button");
  await app.waitFor("id:refresh-button");
  await app.press("id:refresh-button");
  expect(await until(() => world.calls.refresh === 1)).toBe(true);
});

test("switching devices from the device home opens the scan list and back returns", async () => {
  const { app } = await connected();
  await app.press("id:switch-device-button");
  await app.waitFor("id:devices");
  await app.press("id:back");
  await app.waitFor("id:home");
});

async function panel(world: World, blur = false, storage?: Record<string, string>) {
  return open("./App.tsx", { locale: "zh",
    modules: stubs(world),
    platform: "android",
    storage,
    host: {
      params: { panel: true, blur },
      handlers: { "panel.close": null, "panel.openApp": null, "panel.unblur": null },
    },
  });
}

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

test("handoff card appears on the scan list only with a headphone and peers, and claiming moves to the device home", async () => {
  const noPeers = createWorld();
  noPeers.snapshot = {
    ...noPeers.snapshot,
    rev: 2,
    handoff: {
      name: "ThinkPad",
      id: "host-1",
      peers: [],
      headphone: { address: I5_ADDRESS, modelKey: "EARFREE_I5", heldHere: false },
      claiming: false,
    },
  };
  const alone = await start(noPeers);
  await alone.app.waitFor("id:list");
  expect(alone.app.shows("id:handoff-card")).toBe(false);

  const world = createWorld();
  let finishClaim!: () => void;
  world.snapshot = {
    ...world.snapshot,
    rev: 2,
    handoff: {
      name: "ThinkPad",
      id: "host-1",
      peers: [{ id: "p1", name: "Xiaomi 14", online: true, holding: false }],
      headphone: { address: I5_ADDRESS, modelKey: "EARFREE_I5", heldHere: false },
      claiming: false,
      last: { seq: 1, kind: "out", peer: "Xiaomi 14" },
    },
  };
  world.handoffClaimAnswer = () =>
    new Promise<void>((resolve) => {
      finishClaim = () => {
        world.update({
          ...world.connectTo,
          handoff: {
            ...world.snapshot.handoff!,
            claiming: false,
            last: { seq: 2, kind: "in", peer: "Xiaomi 14", releaseMs: 400, connectMs: 1100 },
          },
        });
        resolve();
      };
    });

  const { app } = await start(world);
  await app.waitFor("id:handoff-card");
  expect(app.shows("text:EarFeel-i5")).toBe(true);
  expect(app.shows("text:已切到 Xiaomi 14")).toBe(true);

  const claiming = app.press("id:handoff-claim");
  expect(await until(() => world.calls.handoffClaim === 1)).toBe(true);
  finishClaim();
  await claiming;
  await app.waitFor("id:home");

  await app.press("id:switch-device-button");
  await app.waitFor("id:devices");
  expect(app.shows("id:handoff-card")).toBe(false);
});

test("handoff last-move status localizes each outcome and hides raw English details", async () => {
  const world = createWorld();
  world.snapshot = {
    ...world.snapshot,
    rev: 2,
    handoff: {
      name: "ThinkPad",
      id: "host-1",
      peers: [{ id: "p1", name: "Xiaomi 14", online: true, holding: false }],
      headphone: { address: I5_ADDRESS, modelKey: "EARFREE_I5", heldHere: false },
      claiming: false,
      last: {
        seq: 1,
        kind: "failed",
        peer: "Xiaomi 14",
        ok: true,
        failure: "connect",
        message: "raw english bluez error should stay hidden",
      },
    },
  };
  const { app } = await start(world);
  await app.waitFor("id:handoff-last-failed");
  expect(app.shows("text:本机未能连上耳机，已退回 Xiaomi 14")).toBe(true);
  expect(app.shows("text:raw english bluez error should stay hidden")).toBe(false);

  world.handoffClaimAnswer = () => {
    world.update({
      handoff: {
        ...world.snapshot.handoff!,
        last: { seq: 2, kind: "failed", peer: "Xiaomi 14", failure: "refused", message: "peer refused" },
      },
    });
    throw new Error("peer refused");
  };
  await app.press("id:handoff-claim");
  await app.waitFor("text:Xiaomi 14 未释放耳机");
  expect(app.shows("text:peer refused")).toBe(false);
});

test("settings handoff card shows this device, lists peers and confirms before removing one", async () => {
  const world = createWorld();
  world.snapshot = {
    ...world.snapshot,
    rev: 2,
    handoff: {
      name: "ThinkPad X1",
      id: "host-1",
      peers: [{ id: "p1", name: "Xiaomi 14", online: true, holding: false }],
      claiming: false,
    },
  };
  const { app } = await start(world);
  await app.press("id:nav-settings");
  await app.waitFor("id:settings-handoff");
  expect(app.shows("text:ThinkPad X1")).toBe(true);
  expect(app.shows("id:handoff-peer-p1")).toBe(true);

  app.onDialog(() => "取消");
  await app.press("id:handoff-remove-p1");
  expect(world.calls.handoffForget).toEqual([]);
  expect(app.shows("id:handoff-peer-p1")).toBe(true);

  app.onDialog(() => "移除");
  await app.press("id:handoff-remove-p1");
  await app.waitFor("id:handoff-empty");
  expect(world.calls.handoffForget).toEqual(["p1"]);
  expect(app.shows("id:handoff-peer-p1")).toBe(false);
});

test("handoff shows where the headphone is and which paired devices are online, as the group changes", async () => {
  const world = createWorld();
  world.snapshot = {
    ...world.snapshot,
    rev: 2,
    handoff: {
      name: "ThinkPad X1",
      id: "host-1",
      peers: [
        { id: "p1", name: "Xiaomi 14", online: true, holding: true },
        { id: "p2", name: "iPad", online: false, holding: false },
      ],
      headphone: { address: I5_ADDRESS, modelKey: "EARFREE_I5", heldHere: false, holder: "Xiaomi 14" },
      claiming: false,
    },
  };
  const { app } = await start(world);
  const lineUnder = (name: string) => {
    const texts = app.texts();
    return texts[texts.indexOf(name) + 1];
  };
  await app.waitFor("id:handoff-card");
  expect(lineUnder("EarFeel-i5")).toBe("在 Xiaomi 14 上");

  await app.press("id:nav-settings");
  await app.waitFor("id:settings-handoff");
  expect(lineUnder("Xiaomi 14")).toBe("在线 · 正在用 EarFeel-i5");
  expect(lineUnder("iPad")).toBe("离线");

  world.handoffForgetAnswer = () => {
    world.update({
      handoff: {
        ...world.snapshot.handoff!,
        peers: [{ id: "p1", name: "Xiaomi 14", online: false, holding: false }],
        headphone: { address: I5_ADDRESS, modelKey: "EARFREE_I5", heldHere: false },
      },
    });
  };
  app.onDialog(() => "移除");
  await app.press("id:handoff-remove-p2");
  expect(await until(() => !app.shows("id:handoff-peer-p2"))).toBe(true);
  expect(lineUnder("Xiaomi 14")).toBe("离线");

  await app.press("id:nav-device");
  await app.waitFor("id:handoff-card");
  expect(lineUnder("EarFeel-i5")).toBe("没有设备在用");
});

test("add device page shows QR code, copies and refreshes it, validates locally and pairs", async () => {
  const world = createWorld();
  world.snapshot = {
    ...world.snapshot,
    rev: 2,
    handoff: { name: "ThinkPad X1", id: "host-1", peers: [], claiming: false },
  };
  const { app } = await startCompact(world);
  await app.press("id:tab-settings >> role:tab");
  await app.waitFor("id:handoff-add");
  expect(app.shows("id:tab-bar")).toBe(true);

  await app.press("id:handoff-add");
  await app.waitFor("id:pair-qr");
  await app.waitUntil(() => !app.shows("id:tab-bar"));
  expect(world.calls.handoffInvite).toBe(1);

  await app.press("id:pair-copy");
  expect(app.clipboard()).toBe("openrose-pair:self-1");
  await app.waitFor("text:已复制");

  await app.press("id:pair-paste");
  expect(app.value("id:pair-code-input")).toBe("openrose-pair:self-1");
  await app.press("id:pair-submit");
  await app.waitFor("text:这是本机的配对码，请粘贴另一台设备的配对码。");
  expect(world.calls.handoffPair).toEqual([]);

  await app.press("id:pair-refresh");
  await app.waitUntil(() => world.calls.handoffInvite === 2);
  await app.waitFor("text:复制");

  await app.clear("id:pair-code-input");
  await app.type("id:pair-code-input", "not-a-code");
  await app.press("id:pair-submit");
  await app.waitFor("text:不是有效的配对码，请重新扫码或粘贴。");
  expect(world.calls.handoffPair).toEqual([]);

  await app.clear("id:pair-code-input");
  await app.type("id:pair-code-input", "openrose-pair:remote-ticket");
  await app.press("id:pair-submit");
  await app.waitFor("id:pair-result-ok");
  expect(world.calls.handoffPair).toEqual(["openrose-pair:remote-ticket"]);
  expect(app.shows("text:已与 Xiaomi 14 配对")).toBe(true);
  expect(app.value("id:pair-code-input")).toBe("");

  await app.press("id:back");
  await app.waitFor("id:handoff-peer-peer-paired");
  await app.waitFor("id:tab-bar");
});

test("add device page switches the code card in place when the other device pairs using it", async () => {
  const world = createWorld();
  world.snapshot = {
    ...world.snapshot,
    rev: 2,
    handoff: { name: "ThinkPad X1", id: "host-1", peers: [], claiming: false },
  };
  const { app } = await start(world);
  await app.press("id:nav-settings");
  await app.waitFor("id:handoff-add");
  await app.press("id:handoff-add");
  await app.waitFor("id:pair-qr");

  world.handoffInviteAnswer = () => {
    world.update({
      handoff: { ...world.snapshot.handoff!, peers: [{ id: "p-remote", name: "Pixel 9", online: true, holding: false }] },
    });
    return { code: "openrose-pair:self-2", size: 5, modules: new Array<boolean>(25).fill(true) };
  };
  await app.press("id:pair-refresh");
  await app.waitFor("id:pair-remote-paired");
  expect(app.shows("text:已与 Pixel 9 配对")).toBe(true);
  expect(app.shows("id:pair-qr")).toBe(false);
});

test("the quick panel offers handoff when disconnected with paired devices", async () => {
  const world = createWorld();
  world.snapshot = {
    ...world.snapshot,
    rev: 2,
    handoff: {
      name: "Xiaomi 14",
      id: "host-phone",
      peers: [{ id: "p-pc", name: "ThinkPad", online: true, holding: false }],
      headphone: { address: I5_ADDRESS, modelKey: "EARFREE_I5", heldHere: false },
      claiming: false,
    },
  };
  const app = await panel(world);
  await app.waitFor("id:handoff-card");
  await app.press("id:handoff-claim");
  await app.waitFor("id:battery");
  expect(world.calls.handoffClaim).toBe(1);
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

test("opening an openrose-pair URL navigates to Add device and pairs automatically", async () => {
  const world = createWorld();
  world.snapshot = {
    ...world.snapshot,
    rev: 2,
    handoff: { name: "Xiaomi 14", id: "host-phone", peers: [], claiming: false },
  };
  const { app } = await startCompact(world);
  await app.waitFor("id:list");

  await app.openWithUrl("openrose-pair:from-camera-link");
  await app.waitFor("id:pair-result-ok");
  expect(world.calls.handoffPair).toEqual(["openrose-pair:from-camera-link"]);
  expect(app.shows("text:已与 Xiaomi 14 配对")).toBe(true);
});

test("the add device page scans a pairing QR code and pairs automatically", async () => {
  const world = createWorld();
  world.snapshot = {
    ...world.snapshot,
    rev: 2,
    handoff: { name: "Xiaomi 14", id: "host-phone", peers: [], claiming: false },
  };
  const app = await open("./App.tsx", { locale: "zh", modules: stubs(world), platform: "android", width: 820, height: 640 });
  await app.waitFor("id:list");
  await app.press("id:nav-settings");
  await app.waitFor("id:handoff-add");
  await app.press("id:handoff-add");
  await app.waitFor("id:pair-scan");

  await app.press("id:pair-scan");
  await app.waitFor("id:scan-hint");
  await app.fake("nsh-scanner/camera", "show", [[{ rawValue: "openrose-pair:scanned-ticket" }]]);
  await app.waitFor("id:pair-result-ok");
  expect(world.calls.handoffPair).toEqual(["openrose-pair:scanned-ticket"]);
  expect(app.shows("id:scan-page")).toBe(false);
});

test("the scanner keeps scanning past a QR code that is no pairing code", async () => {
  const world = createWorld();
  world.snapshot = {
    ...world.snapshot,
    rev: 2,
    handoff: { name: "Xiaomi 14", id: "host-phone", peers: [], claiming: false },
  };
  const app = await open("./App.tsx", { locale: "zh", modules: stubs(world), platform: "android", width: 820, height: 640 });
  await app.waitFor("id:list");
  await app.press("id:nav-settings");
  await app.waitFor("id:handoff-add");
  await app.press("id:handoff-add");
  await app.waitFor("id:pair-scan");
  await app.press("id:pair-scan");
  await app.waitFor("id:scan-hint");

  await app.fake("nsh-scanner/camera", "show", [[{ rawValue: "https://example.com" }]]);
  await app.waitFor("id:scan-wrong-code");
  expect(world.calls.handoffPair).toEqual([]);

  await app.fake("nsh-scanner/camera", "show", [[{ rawValue: "openrose-pair:second-try" }]]);
  await app.waitFor("id:pair-result-ok");
  expect(world.calls.handoffPair).toEqual(["openrose-pair:second-try"]);
});

test("the scanner says when the camera is refused and leads back", async () => {
  const world = createWorld();
  world.snapshot = {
    ...world.snapshot,
    rev: 2,
    handoff: { name: "Xiaomi 14", id: "host-phone", peers: [], claiming: false },
  };
  const app = await open("./App.tsx", { locale: "zh", modules: stubs(world), platform: "android", width: 820, height: 640 });
  await app.waitFor("id:list");
  await app.fake("nsh-scanner/camera", "access", ["denied"]);
  await app.press("id:nav-settings");
  await app.waitFor("id:handoff-add");
  await app.press("id:handoff-add");
  await app.waitFor("id:pair-scan");
  await app.press("id:pair-scan");

  await app.waitFor("text:需要相机权限才能扫码");
  await app.press("id:scan-close");
  await app.waitFor("id:pair-page");
  expect(app.shows("id:scan-page")).toBe(false);
});

test("settings opens the about page with project links, credits, and open-link error handling", async () => {
  const { app } = await start();
  await app.waitFor("id:list");
  await app.press("id:nav-settings");
  await app.waitFor("id:settings-about");
  await app.press("id:settings-about");
  await app.waitFor("id:about-page");

  expect(app.shows("id:about-project")).toBe(true);
  expect(app.shows("text:GPL-3.0-or-later")).toBe(true);
  expect(app.shows("id:about-credits")).toBe(true);
  expect(app.shows("text:OppoPods")).toBe(true);
  expect(app.shows("text:NSH")).toBe(true);
  expect(app.shows("text:nsh-miuix")).toBe(true);
  expect(app.shows("text:iroh")).toBe(true);
  expect(app.shows("text:libxposed")).toBe(true);
  expect(app.shows("text:Lucide")).toBe(true);

  await app.press("id:about-link-repo");
  await app.press("id:about-link-issues");
  await app.press("id:about-credit-oppopods");
  await app.press("id:about-credit-nsh");
  await app.press("id:about-credit-nsh-miuix");
  await app.press("id:about-credit-iroh");
  await app.press("id:about-credit-libxposed");
  await app.press("id:about-credit-lucide");
  expect(app.openedUrls()).toEqual([
    "https://github.com/DOHEX/OpenRose",
    "https://github.com/DOHEX/OpenRose/issues",
    "https://github.com/1812z/OppoPods",
    "https://github.com/longbridge/nsh",
    "https://github.com/ShintoKosei/nsh-miuix",
    "https://github.com/n0-computer/iroh",
    "https://github.com/libxposed/api",
    "https://lucide.dev",
  ]);
  expect(app.shows("id:about-open-error")).toBe(false);

  await app.failOpenUrls("https://lucide.dev");
  await app.press("id:about-credit-lucide");
  await app.waitFor("id:about-open-error");
  expect(app.shows("text:无法打开链接")).toBe(true);
});

test("on Android with the module enabled, the settings header restarts the picked scope apps and reports each in the dialog", async () => {
  const desktop = await start();
  await desktop.app.press("id:nav-settings");
  await desktop.app.waitFor("id:settings");
  expect(desktop.app.shows("id:scope-restart")).toBe(false);

  const bare = createWorld();
  bare.update({ lsposed: false });
  const without = await open("./App.tsx", { locale: "zh", modules: stubs(bare), platform: "android", width: 400, height: 800 });
  await without.waitFor("id:list");
  await without.press("id:tab-settings >> role:tab");
  await without.waitFor("id:settings");
  expect(without.shows("id:scope-restart")).toBe(false);

  const world = createWorld();
  world.update({ lsposed: true });
  const app = await open("./App.tsx", { locale: "zh", modules: stubs(world), platform: "android", width: 400, height: 800 });
  await app.waitFor("id:list");
  await app.press("id:tab-settings >> role:tab");
  await app.waitFor("id:scope-restart");
  await app.press("id:scope-restart");
  await app.waitFor("id:scope-dialog");
  for (const scoped of world.scopeApps) {
    expect(app.accessibility(`id:scope-app-${scoped.package}`)?.checked).toBe("true");
  }
  await app.press("id:scope-app-com.android.systemui");
  expect(await until(() => app.accessibility("id:scope-app-com.android.systemui")?.checked === "false")).toBe(true);
  world.restartScopeAnswer = () => [
    { package: "com.android.bluetooth", state: "restarted" },
    { package: "com.xiaomi.bluetooth", state: "notRunning" },
    { package: "com.milink.service", state: "stopped" },
  ];
  await app.press("id:scope-confirm");
  await app.waitFor("id:scope-finish");
  expect(world.calls.restartScope).toEqual([["com.android.bluetooth", "com.xiaomi.bluetooth", "com.milink.service"]]);
  const stateOf = (label: string) => {
    const texts = app.texts();
    return texts[texts.lastIndexOf(label) + 1];
  };
  expect(stateOf("蓝牙")).toBe("已重启");
  expect(stateOf("小米蓝牙")).toBe("未在运行，下次启动时载入模块");
  expect(stateOf("互联互通服务")).toBe("已结束，下次使用时启动");
  expect(stateOf("系统界面")).toBe("已跳过");
  await app.press("id:scope-finish");
  await app.waitUntil(() => !app.shows("id:scope-dialog"));

  world.restartScopeAnswer = () => {
    throw new Error("nosu");
  };
  await app.press("id:scope-restart");
  await app.waitFor("id:scope-dialog");
  await app.press("id:scope-confirm");
  await app.waitFor("id:scope-problem");
  expect(app.shows("text:OpenRose 没有 Root 权限")).toBe(true);
  expect(app.accessibility("id:scope-app-com.android.bluetooth")?.checked).toBe("true");
  expect(app.shows("text:重试")).toBe(true);
  world.restartScopeAnswer = () => {
    throw new Error("denied");
  };
  await app.press("id:scope-confirm");
  await app.waitFor("text:Root 授权被拒绝或没有回应");
  await app.press("id:scope-cancel");
  await app.waitUntil(() => !app.shows("id:scope-dialog"));
  expect(world.calls.restartScope.length).toBe(3);
});

function remoteWorld(over: Partial<NonNullable<NonNullable<World["snapshot"]["handoff"]>["headphone"]>> = {}) {
  const world = createWorld();
  world.snapshot = {
    ...world.snapshot,
    rev: 2,
    handoff: {
      name: "ThinkPad",
      id: "host-1",
      peers: [{ id: "p1", name: "Xiaomi 14", online: true, holding: true }],
      headphone: {
        address: I5_ADDRESS,
        modelKey: "EARFREE_I5",
        heldHere: false,
        holder: "Xiaomi 14",
        remote: { phase: "loaded", values: { ...i5Values, bassBoost: 1, spatialAudio: false }, pending: [] },
        ...over,
      },
      claiming: false,
    },
  };
  return world;
}

test("the handoff card shows the remote headphone's battery and switches its noise mode through the holder", async () => {
  const world = remoteWorld();
  const { app } = await start(world);
  await app.waitFor("id:handoff-remote");
  expect(app.shows("text:左耳 100% · 右耳 98%")).toBe(true);
  expect(app.accessibility("id:handoff-remote-noise >> role:tab[降噪]")?.selected).toBe(true);
  const held = await pressHoldingRemote(app, world, "id:handoff-remote-noise >> role:tab[通透]");
  expect(held.write.command).toEqual({ kind: "setNoiseMode", mode: "transparency" });
  expect(world.calls.send).toEqual([]);
  expect(await until(() => app.shows("id:write-noiseMode-pending"))).toBe(true);
  held.write.resolve({ result: "confirmed" });
  await held.done;
  await app.waitFor("id:write-noiseMode-confirmed");
});

test("the remote device page has only the settings the holder takes, and writes go to the holder", async () => {
  const world = remoteWorld();
  const { app } = await start(world);
  await app.press("id:handoff-remote");
  await app.waitFor("id:remote");
  expect(app.shows("text:由 Xiaomi 14 连接")).toBe(true);
  for (const id of ["battery", "noise", "eq", "remote-game", "find", "remote-claim", "firmware"]) {
    expect(app.shows(`id:${id}`)).toBe(true);
  }
  expect(app.shows("id:eq-bands")).toBe(false);
  for (const id of ["connection", "more-card", "audio-mode", "multipoint", "disconnect", "wear", "levels"]) {
    expect(app.shows(`id:${id}`)).toBe(false);
  }

  const bass = await pressHoldingRemote(app, world, "id:eq-preset >> role:tab[摇滚]");
  expect(bass.write.command.kind).toBe("setEqPreset");
  bass.write.resolve({ result: "confirmed" });
  await bass.done;

  const game = await pressHoldingRemote(app, world, "id:game-mode");
  expect(game.write.command).toEqual({ kind: "setGameMode", enabled: true });
  game.write.resolve({ result: "confirmed" });
  await game.done;
  expect(world.calls.send).toEqual([]);

  await app.press("id:remote-claim");
  expect(await until(() => world.calls.handoffClaim === 1)).toBe(true);
  await app.waitFor("id:home");
  expect(app.shows("id:remote")).toBe(false);
});

test("a holder that is offline shows its name, no remote controls and only the claim button", async () => {
  const world = remoteWorld({ holder: null, remote: null, holderOffline: "Xiaomi 14" });
  const { app } = await start(world);
  await app.waitFor("id:handoff-card");
  expect(app.shows("text:在 Xiaomi 14 上 · 离线")).toBe(true);
  expect(app.shows("id:handoff-claim")).toBe(true);
  expect(app.shows("id:handoff-remote")).toBe(false);
  expect(app.shows("id:handoff-remote-noise")).toBe(false);
});

const remoteRefusals = [
  ["switching", "耳机正在切换"],
  ["offline", "对方不在线"],
  ["outdated", "对方版本过旧"],
] as const;

for (const [result, copy] of remoteRefusals) {
  test(`a remote write that cannot run says why: ${result}`, async () => {
    const world = remoteWorld();
    const { app } = await start(world);
    await app.press("id:handoff-remote");
    await app.waitFor("id:remote");
    const held = await pressHoldingRemote(app, world, "role:tab[通透]");
    held.write.resolve({ result });
    await held.done;
    await app.waitFor(`id:write-noiseMode-${result}`);
    expect(app.shows(`text:${copy}`)).toBe(true);
    expect(app.shows("id:report-noiseMode")).toBe(false);
  });
}

test("a remote write that does not take offers the report with the holder's log and the remote headphone", async () => {
  const world = remoteWorld();
  const { app } = await start(world);
  await app.press("id:handoff-remote");
  await app.waitFor("id:remote");
  const held = await pressHoldingRemote(app, world, "role:tab[通透]");
  held.write.resolve({ result: "unconfirmed", log: [logLine(2, "rx", "AA11"), logLine(1, "tx", "BB22")] });
  await held.done;
  await app.waitFor("id:report-noiseMode");
  expect(world.calls.send).toEqual([]);
  await app.press("id:report-noiseMode-send");
  await app.waitFor("text:已在浏览器打开反馈表单，提交后我们会尽快修复。");
  const url = decodeURIComponent(app.openedUrls()[0] ?? "");
  expect(url.includes("[EARFREE-i5] noiseMode: unconfirmed")).toBe(true);
  expect(url.includes("+40ms tx BB22\n+80ms rx AA11")).toBe(true);
});

test("ringing a remote headphone asks first and names the device it is connected to", async () => {
  const world = remoteWorld();
  const { app } = await start(world);
  await app.press("id:handoff-remote");
  await app.waitFor("id:remote");
  app.onDialog(() => "开始响铃");
  const held = await pressHoldingRemote(app, world, "id:find-left");
  expect(held.write.command).toEqual({ kind: "findDevice", target: "left" });
  expect(app.dialogs()[0]?.title).toBe("让耳机响铃？");
  expect(app.dialogs()[0]?.message ?? "").toContain("Xiaomi 14");
  const handoff = world.snapshot.handoff!;
  const headphone = handoff.headphone!;
  const ringing = { ...headphone.remote!, values: { ...headphone.remote!.values, findLeft: true } };
  world.update({ handoff: { ...handoff, headphone: { ...headphone, remote: ringing } } });
  held.write.resolve({ result: "written" });
  await held.done;
  await app.waitFor("id:ringing");
  expect(world.calls.send).toEqual([]);
});

test("the diagnostics log shows a command another device sent as a remote line", async () => {
  const world = createWorld();
  world.log = { rev: 2, total: 1, lines: [logLine(1, "remote", "", "Xiaomi 14: setNoiseMode")] };
  const { app } = await connected(world);
  await app.press("id:nav-diagnostics");
  await app.waitFor("id:diagnostics");
  await app.press("id:diag-open-log");
  await app.waitFor("text:Xiaomi 14: setNoiseMode");
  expect(app.shows("text:远程")).toBe(true);
});

const RELEASES = "GET https://api.github.com/repos/DOHEX/OpenRose/releases?per_page=30";
const RELEASE_PAGE = "https://github.com/DOHEX/OpenRose/releases/tag/";

function release(tag: string, prerelease: boolean) {
  return { tag_name: tag, name: tag, draft: false, prerelease, html_url: RELEASE_PAGE + tag };
}

const futureReleases = [
  release("v99.1.0-beta.1", true),
  release("v99.0.0", false),
  release("v0.0.1", false),
];

async function startWithReleases(releases: unknown[], storage: Record<string, string> = {}) {
  const asked = { count: 0 };
  const app = await open("./App.tsx", {
    locale: "zh",
    modules: stubs(createWorld()),
    platform: "linux",
    width: 820,
    height: 640,
    storage,
    network: {
      [RELEASES]: () => {
        asked.count++;
        return { status: 200, body: releases };
      },
    },
  });
  return { app, asked };
}

test("a newer stable release leads the device tab; View opens its page and Later closes it for that version", async () => {
  const { app, asked } = await startWithReleases(futureReleases);
  await app.waitFor("id:update-notice");
  expect(asked.count).toBe(1);
  expect(app.shows("text:新版本 99.0.0 可用")).toBe(true);
  await app.press("id:update-notice-open");
  await app.waitUntil(() => app.openedUrls().length === 1);
  expect(app.openedUrls()[0]).toBe(RELEASE_PAGE + "v99.0.0");
  await app.press("id:update-notice-dismiss");
  await app.waitFor("id:update-notice", { state: "gone" });
  expect(app.storage().updateDismissed).toBe("99.0.0");
  await app.press("id:nav-settings");
  await app.waitFor("id:update-open");
  expect(app.shows("text:新版本 99.0.0 可用")).toBe(true);
});

test("the launch check runs at most once a day and not at all when turned off", async () => {
  const recent = await startWithReleases(futureReleases, { updateCheckedAt: String(Date.now() - 60_000) });
  await recent.app.waitFor("id:list");
  await recent.app.wait(500);
  expect(recent.asked.count).toBe(0);
  expect(recent.app.shows("id:update-notice")).toBe(false);

  const off = await startWithReleases(futureReleases, { updateCheck: "off" });
  await off.app.waitFor("id:list");
  await off.app.wait(500);
  expect(off.asked.count).toBe(0);
  await off.app.press("id:nav-settings");
  await off.app.waitFor("id:update");
  expect(off.app.shows("text:不再自动检查；仍可在下方手动检查")).toBe(true);
  await off.app.press("id:update-check");
  await off.app.waitFor("id:update-open");
  expect(off.asked.count).toBe(1);
});

test("following the beta channel checks again and offers the newer beta", async () => {
  const { app, asked } = await startWithReleases(futureReleases);
  await app.waitFor("id:update-notice");
  await app.press("id:nav-settings");
  await app.waitFor("id:update");
  await app.press("role:tab[测试版]");
  await app.waitUntil(() => asked.count === 2);
  await app.waitFor("text:新版本 99.1.0-beta.1 可用");
  expect(app.storage().updateChannel).toBe("beta");
});

test("the update card says when the app is up to date and when a check fails", async () => {
  const { app } = await startWithReleases([release("v0.0.1", false)]);
  await app.waitFor("id:list");
  await app.press("id:nav-settings");
  await app.waitFor("text:已是最新版本");
  expect(app.shows("id:update-notice")).toBe(false);

  const offline = await start();
  await offline.app.waitFor("id:list");
  await offline.app.press("id:nav-settings");
  await offline.app.waitFor("text:检查失败，请稍后再试");
});

test("turning off automatic checks discards an in-flight release response", async () => {
  let finish!: () => void;
  const gate = new Promise<void>((resolve) => {
    finish = resolve;
  });
  let requested = false;
  let responded = false;
  const app = await open("./App.tsx", {
    locale: "zh",
    modules: stubs(createWorld()),
    platform: "linux",
    width: 820,
    height: 640,
    storage: { updateCheckedAt: String(Date.now() - 60_000) },
    network: {
      [RELEASES]: async () => {
        requested = true;
        await gate;
        responded = true;
        return { status: 200, body: futureReleases };
      },
    },
  });
  await app.waitFor("id:list");
  await app.press("id:nav-settings");
  await app.waitFor("id:update-check");
  const checking = app.press("id:update-check");
  expect(await until(() => requested)).toBe(true);
  await app.press("id:update-auto");
  expect(responded).toBe(false);
  finish();
  await checking;
  await app.waitUntil(() => responded);
  await app.wait(200);
  expect(app.shows("id:update-open")).toBe(false);
  expect(app.shows("text:自动检查已关闭")).toBe(true);
  await app.press("id:nav-device");
  await app.waitFor("id:list");
  expect(app.shows("id:update-notice")).toBe(false);
});
