// Real session, real window, from `app/`:
//   nsh test .live/screens.test.tsx --target linux
// Connects to the i5 that is near this machine (read-only: handshake and refresh, no setters) and saves a
// screenshot of every screen in light and dark to `..live/shots/`. It lives in a hidden directory so the plain
// `nsh test` (headless, no hardware) does not pick it up.
import { expect, open, test } from "nsh/test";

for (const scheme of ["light", "dark"] as const) {
  test(`i5 screens, ${scheme}`, async () => {
    const dir = `.live/shots/live-${scheme}`;
    const app = await open("../App.tsx", { colorScheme: scheme, width: 460, height: 800 });
    await app.waitFor("id:devices", { timeout: 20000 });
    await app.waitUntil(() => app.shows("id:list") || app.shows("id:list-empty"), { timeout: 30000 });
    await app.screenshot(`${dir}/1-devices.png`);
    expect(app.shows("text:EarFeel-i5")).toBe(true);
    await app.press("text:EarFeel-i5");
    await app.waitFor("id:home", { timeout: 60000 });
    await app.waitUntil(() => app.shows("text:加载完成"), { timeout: 60000 });
    await app.wait(800);
    await app.screenshot(`${dir}/2-home.png`);
    console.log(scheme, "home texts:", JSON.stringify(app.texts()));
    await app.scroll("id:home", 400);
    await app.wait(400);
    await app.screenshot(`${dir}/2b-home-scrolled.png`);
    await app.press("role:tab[更多设置]");
    await app.waitFor("id:more");
    await app.wait(500);
    await app.screenshot(`${dir}/3-more.png`);
    await app.scroll("id:more", 500);
    await app.wait(400);
    await app.screenshot(`${dir}/3b-more-scrolled.png`);
    await app.press("role:tab[诊断]");
    await app.waitFor("id:diagnostics");
    await app.wait(500);
    await app.screenshot(`${dir}/4-diagnostics-levels.png`);
    await app.press("role:tab[原始报文]");
    await app.waitFor("id:log");
    await app.wait(500);
    await app.screenshot(`${dir}/5-diagnostics-log.png`);
    await app.press("role:tab[主页]");
    await app.press("id:device-menu-button");
    await app.wait(500);
    await app.screenshot(`${dir}/6-device-menu.png`);
    await app.press("id:menu-disconnect");
    await app.waitFor("id:devices");
  }, 240000);
}
