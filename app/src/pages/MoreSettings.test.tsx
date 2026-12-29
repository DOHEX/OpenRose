import { expect, test } from "nsh/test";
import { createHarness } from "../../testing/helpers";
import { I5_ADDRESS, createWorld, i5Values, pressHolding, until } from "../../testing/world";

const { connected } = createHarness("../../App.tsx");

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
  await app.press("id:hearing-protection >> role:button");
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
  const world = createWorld();
  const inCaseValues = {
    ...i5Values,
    battery: {
      ...i5Values.battery,
      right: { percent: 80, charging: true, inCase: true, raw: 80 },
    },
  };
  world.connectTo = { ...world.connectTo, values: inCaseValues };
  const { app } = await connected(world);
  await app.press("id:more-find");
  await app.waitFor("id:find");
  expect(app.shows("text:在盒中 · 80%")).toBe(true);
  await app.press("id:find-left");
  await app.waitFor("text:让左耳响铃？");
  const held = await pressHolding(app, world, "role:dialog >> role:button[开始响铃]");
  expect(held.write.command).toEqual({ kind: "findDevice", target: "left" });
  world.update({ values: { ...inCaseValues, findLeft: true } });
  held.write.resolve({ result: "written" });
  await held.done;
  await app.waitFor("id:ringing");
  expect(app.shows("id:ringing >> text:左耳正在响铃")).toBe(true);
  expect(app.shows("id:write-findDevice-pending")).toBe(false);
  expect(app.shows("id:write-findDevice-written")).toBe(false);
  expect(app.shows("id:report-findDevice")).toBe(false);

  await app.press("id:find-both");
  await app.waitFor("text:让两只耳机响铃？");
  const bothHeld = await pressHolding(app, world, "role:dialog >> role:button[开始响铃]");
  expect(bothHeld.write.command).toEqual({ kind: "findDevice", target: "both" });
  world.update({ values: { ...inCaseValues, findLeft: true, findRight: true } });
  bothHeld.write.resolve({ result: "written" });
  await bothHeld.done;
  await app.waitFor("id:ringing >> text:双耳正在响铃");

  const stopHeld = await pressHolding(app, world, "id:find-stop");
  expect(stopHeld.write.command).toEqual({ kind: "findDevice", target: "stop" });
  world.update({ values: { ...inCaseValues, findLeft: false, findRight: false } });
  stopHeld.write.resolve({ result: "written" });
  await stopHeld.done;
  expect(app.shows("id:ringing")).toBe(false);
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
  await app.press("id:find-left");
  await app.waitFor("text:让耳机响铃？");
  const held = await pressHolding(app, world, "role:dialog >> role:button[开始响铃]");
  expect(held.write.command).toEqual({ kind: "findDevice", target: "left" });
  world.update({ values: { ...i5Values, findLeft: true } });
  held.write.resolve({ result: "written" });
  await held.done;
  await app.waitFor("id:ringing");
});
