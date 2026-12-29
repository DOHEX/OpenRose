import { expect, test } from "nsh/test";
import { createHarness } from "../../testing/helpers";
import { I5_ADDRESS, createWorld, i5Values, logLine, pressHoldingRemote, stubs, until, type World } from "../../testing/world";

const { openApp, start, startCompact, connected, panel } = createHarness("../../App.tsx");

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

  await app.press("id:handoff-remove-p1");
  await app.waitFor("text:移除「Xiaomi 14」？");
  await app.press("role:dialog >> role:button[取消]");
  await app.waitFor("text:移除「Xiaomi 14」？", { state: "gone" });
  expect(world.calls.handoffForget).toEqual([]);
  expect(app.shows("id:handoff-peer-p1")).toBe(true);

  await app.press("id:handoff-remove-p1");
  await app.waitFor("text:移除「Xiaomi 14」？");
  await app.press("role:dialog >> role:button[移除]");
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
  await app.press("id:handoff-remove-p2");
  await app.waitFor("text:移除「iPad」？");
  await app.press("role:dialog >> role:button[移除]");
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
  const app = await openApp({ locale: "zh", modules: stubs(world), platform: "android", width: 820, height: 640 });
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
  const app = await openApp({ locale: "zh", modules: stubs(world), platform: "android", width: 820, height: 640 });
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
  const app = await openApp({ locale: "zh", modules: stubs(world), platform: "android", width: 820, height: 640 });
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
  await app.press("id:find-left");
  await app.waitFor("text:让左耳响铃？");
  expect(app.texts().some((line) => line.includes("Xiaomi 14"))).toBe(true);
  const held = await pressHoldingRemote(app, world, "role:dialog >> role:button[开始响铃]");
  expect(held.write.command).toEqual({ kind: "findDevice", target: "left" });
  const handoff = world.snapshot.handoff!;
  const headphone = handoff.headphone!;
  const ringing = { ...headphone.remote!, values: { ...headphone.remote!.values, findLeft: true } };
  world.update({ handoff: { ...handoff, headphone: { ...headphone, remote: ringing } } });
  held.write.resolve({ result: "written" });
  await held.done;
  await app.waitFor("id:ringing");
  expect(app.shows("id:ringing >> text:左耳正在响铃")).toBe(true);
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
