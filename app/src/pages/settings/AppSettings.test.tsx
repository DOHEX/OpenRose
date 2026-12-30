import { expect, test } from "nsh/test";
import { createHarness } from "../../../testing/helpers";
import { createWorld, stubs, until } from "../../../testing/world";

const { openApp, start, startCompact, connected } = createHarness("../../../App.tsx");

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
  const app = await openApp({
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

  const reopened = await openApp({ locale: "zh",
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
  const app = await openApp({ locale: "zh", modules: stubs(createWorld()), ...phone });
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

  const reopened = await openApp({ locale: "zh", modules: stubs(createWorld()), ...phone, storage: { tabBarStyle: "docked" } });
  await reopened.waitFor("id:list");
  await reopened.waitFor("id:tab-bar");
  expect(reopened.viewStyle("id:glass-nav-bar-capsule")!.cornerRadii).toBeFalsy();
});

test("on Android 13 and later the global blur switch toggles frosted glass across bars regardless of tab bar style, and is kept", async () => {
  const android13 = { platform: { name: "android", os: "android", version: "33", idiom: "phone", desktop: false } };
  const phone = { platform: "android" as const, width: 400, height: 800 };
  const app = await openApp({ locale: "zh", modules: { ...stubs(createWorld()), nsh: android13 }, ...phone });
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

  const reopened = await openApp({ locale: "zh",
    modules: { ...stubs(createWorld()), nsh: android13 },
    ...phone,
    storage: { blur: "off" },
  });
  await reopened.waitFor("id:list");
  await reopened.waitUntil(() => reopened.viewStyle("id:glass-nav-bar-capsule")!.backgroundColor === opaque);
});

test("iOS and macOS expose global blur control, while compact Linux hides blur and keeps tab bar style", async () => {
  const ios = await openApp({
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

  const macos = await openApp({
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
  const without = await openApp({ locale: "zh", modules: stubs(bare), platform: "android", width: 400, height: 800 });
  await without.waitFor("id:list");
  await without.press("id:tab-settings >> role:tab");
  await without.waitFor("id:settings");
  expect(without.shows("id:scope-restart")).toBe(false);

  const world = createWorld();
  world.update({ lsposed: true });
  const app = await openApp({ locale: "zh", modules: stubs(world), platform: "android", width: 400, height: 800 });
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
  const app = await openApp({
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
  const app = await openApp({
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

test("scope restart dialog keeps action buttons inside dialog bounds on a short window with safe areas", async () => {
  const world = createWorld();
  world.update({ lsposed: true });
  const app = await openApp({
    locale: "zh",
    modules: stubs(world),
    platform: "android",
    width: 840,
    height: 480,
    safeArea: { top: 24, bottom: 24, left: 0, right: 0 },
  });
  await app.waitFor("id:list");
  await app.press("id:nav-settings");
  await app.waitFor("id:scope-restart");
  await app.press("id:scope-restart");
  await app.waitFor("id:scope-dialog");
  const panel = app.layout("id:dialog-panel")!;
  const confirmBtn = app.layout("id:scope-confirm")!;
  const cancelBtn = app.layout("id:scope-cancel")!;
  expect(confirmBtn.y + confirmBtn.height).toBeLessThanOrEqual(panel.y + panel.height);
  expect(cancelBtn.y + cancelBtn.height).toBeLessThanOrEqual(panel.y + panel.height);
  await app.press("id:scope-cancel");
  await app.waitUntil(() => !app.shows("id:scope-dialog"));
});

test("scope restart dialog scrolls back to the top to reveal a failure after scrolling a long scope list", async () => {
  const world = createWorld();
  world.update({ lsposed: true });
  world.scopeApps = Array.from({ length: 10 }, (_, i) => ({
    package: `com.example.scope${i}`,
    label: `Scope App ${i}`,
  }));
  world.restartScopeAnswer = () => Promise.reject(new Error("denied"));
  const app = await openApp({
    locale: "zh",
    modules: stubs(world),
    platform: "android",
    width: 400,
    height: 700,
  });
  await app.waitFor("id:list");
  await app.press("id:tab-settings >> role:tab");
  await app.waitFor("id:scope-restart");
  await app.press("id:scope-restart");
  await app.waitFor("id:scope-list");
  await app.scroll("id:scope-list", 600);
  await app.press("id:scope-confirm");
  await app.waitFor("id:scope-problem");
  const list = app.layout("id:scope-list")!;
  const alert = app.layout("id:scope-problem")!;
  expect(alert.y).toBeGreaterThanOrEqual(list.y);
  expect(alert.y + alert.height).toBeLessThanOrEqual(list.y + list.height);
});
