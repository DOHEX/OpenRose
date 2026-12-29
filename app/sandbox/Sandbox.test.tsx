import { expect, open, test } from "nsh/test";
import { createWorld, stubs } from "../testing/world";

test("sandbox exposes a touch trigger on Android to switch models and HyperOS states", async () => {
  const app = await open("../Sandbox.tsx", { locale: "zh", platform: "android", width: 390, height: 844 });
  await app.waitFor("id:home");
  expect(app.shows("id:sandbox-trigger")).toBe(true);
  expect(app.shows("id:background-guide")).toBe(false);

  await app.press("label:打开 Sandbox 选择器");
  await app.type("label:搜索型号或设置", "省电");
  await app.waitFor("text:后台运行：省电受限引导");
  await app.press("text:后台运行：省电受限引导");
  await app.waitFor("id:background-guide");

  await app.press("label:打开 Sandbox 选择器");
  await app.type("label:搜索型号或设置", "CERAMICS_MK2");
  await app.waitFor("text:CERAMICS-MK2 (CERAMICS_MK2)");
  await app.press("text:CERAMICS-MK2 (CERAMICS_MK2)");
  await app.waitFor("id:eq-bands");

  await app.press("text:诊断");
  await app.waitFor("id:diagnostics");
  expect(app.shows("text:BLE GATT")).toBe(true);

  await app.press("text:设置");
  await app.waitFor("id:scope-restart");
  await app.press("id:scope-restart");
  await app.waitFor("id:scope-dialog");
  expect(app.shows("text:小米蓝牙")).toBe(true);
});

test("sandbox hides the touch trigger on desktop", async () => {
  const app = await open("../Sandbox.tsx", { locale: "zh", platform: "linux", width: 820, height: 640 });
  await app.waitFor("id:home");
  expect(app.shows("id:sandbox-trigger")).toBe(false);
});

test("dev entry starts on the real backend and toggles demo mode via 5 version taps", async () => {
  const world = createWorld();
  const app = await open("../Dev.tsx", {
    locale: "zh",
    modules: stubs(world),
    platform: "android",
    width: 390,
    height: 844,
  });
  await app.waitFor("id:list");
  expect(app.shows("id:sandbox-trigger")).toBe(false);

  await app.press("text:设置");
  await app.waitFor("id:settings-about");
  await app.press("id:settings-about");
  await app.waitFor("id:about-page");

  await app.press("id:about-version-row");
  await app.press("id:about-version-row");
  await app.waitFor("text:再点 3 次进入演示模式");
  await app.press("id:about-version-row");
  await app.press("id:about-version-row");
  await app.press("id:about-version-row");

  await app.waitFor("text:演示模式已开启（连点 5 次退出）");
  expect(app.shows("id:sandbox-trigger")).toBe(true);

  await app.press("label:打开 Sandbox 选择器");
  await app.waitFor("text:退出演示模式（返回真实设备）");
  await app.press("text:退出演示模式（返回真实设备）");

  await app.waitUntil(() => !app.shows("id:sandbox-trigger"));
  expect(app.shows("text:演示模式已开启（连点 5 次退出）")).toBe(false);
});

test("release entry does not expose the version-tap demo mode", async () => {
  const world = createWorld();
  const app = await open("../App.tsx", {
    locale: "zh",
    modules: stubs(world),
    platform: "android",
    width: 390,
    height: 844,
  });
  await app.waitFor("id:list");
  await app.press("text:设置");
  await app.waitFor("id:settings-about");
  await app.press("id:settings-about");
  await app.waitFor("id:about-page");
  expect(app.shows("id:sandbox-trigger")).toBe(false);
  expect(app.shows("text:演示模式已开启（连点 5 次退出）")).toBe(false);
});
