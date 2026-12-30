import { expect, test } from "nsh/test";
import { createHarness } from "../../testing/helpers";
import { I5_ADDRESS, createWorld, logLine, stubs } from "../../testing/world";

const { openApp, start, connected } = createHarness("../../App.tsx");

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
  const app = await openApp({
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

test("diagnostics shares and clears the raw log from the overflow menu on mobile", async () => {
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
  const app = await openApp({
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
  await app.waitFor("id:log-copy");
  await app.waitFor("id:log-more");
  expect(app.shows("id:log-export")).toBe(false);
  expect(app.shows("id:log-share")).toBe(false);
  await app.press("id:log-more");
  await app.waitFor("id:log-share");
  await app.press("id:log-share");
  await app.waitUntil(() => shared.length === 1);
  expect(shared[0]!.text?.includes("08ee0000")).toBe(true);
  expect(shared[0]!.text?.includes("09ff0000")).toBe(true);

  await app.waitFor("label:暂停");
  await app.press("label:暂停");
  await app.waitFor("id:log-paused-banner");
  await app.waitFor("label:继续");
  await app.press("label:继续");
  expect(app.shows("id:log-paused-banner")).toBe(false);

  await app.press("id:log-more");
  await app.waitFor("id:log-clear");
  await app.press("id:log-clear");
  await app.waitUntil(() => world.calls.clearLog === 1);
  await app.waitFor("id:log-empty");
  await app.waitUntil(() => !app.shows("label:暂停"));
});

test("diagnostics folds export and clear into the overflow menu when the desktop content pane is narrow", async () => {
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
  const app = await openApp({
    locale: "zh",
    platform: "linux",
    width: 680,
    height: 640,
    modules: {
      ...stubs(world),
      "nsh/desktop": {
        "FileDialog.saveFile": () => "/tmp/openrose-narrow.txt",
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
  await app.waitFor("id:log-copy");
  await app.waitFor("id:log-more");
  expect(app.shows("id:log-export")).toBe(false);
  await app.press("id:log-more");
  await app.waitFor("id:log-export");
  await app.press("id:log-export");
  await app.waitUntil(() => saved.length === 1);
  expect(saved[0]!.path).toBe("/tmp/openrose-narrow.txt");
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
