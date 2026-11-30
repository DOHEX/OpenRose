// The scripted session (preview/) in a real window: `nsh test .live/previews.test.tsx --target linux` from `app/`.
// Saves screenshots of every screen in light and dark, with the states a live device rarely shows (pending, mismatch,
// unconfirmed, a model with custom EQ and only static capabilities, English) to `.live/shots/<scheme>/`.
import { expect, open, test } from "nsh/test";

type App = Awaited<ReturnType<typeof open>>;

async function shot(app: App, scheme: string, name: string, settle = 450) {
  await app.wait(settle);
  await app.screenshot(`.live/shots/${scheme}/${name}.png`);
}

async function toDevice(app: App, text: string, id: string) {
  await app.waitFor(`id:${id}`, { timeout: 15000 });
  await app.press(`text:${text}`);
  await app.waitFor("id:home", { timeout: 15000 });
  await app.waitFor("text:加载完成", { timeout: 15000 });
}

for (const scheme of ["light", "dark"] as const) {
  test(`i5, ${scheme}`, async () => {
    const app = await open("../Preview.tsx", { colorScheme: scheme, width: 460, height: 800 });
    await app.waitFor("id:list-scanning", { timeout: 15000 });
    await shot(app, scheme, "01-devices-scanning", 200);
    await app.waitFor("id:list", { timeout: 15000 });
    await shot(app, scheme, "02-devices", 900);
    await app.press("text:EarFeel-i5");
    await app.waitFor("id:home", { timeout: 15000 });
    await shot(app, scheme, "03-home-connecting", 250);
    await app.waitFor("text:加载完成", { timeout: 15000 });
    await shot(app, scheme, "04-home", 700);
    await app.scroll("id:home", 500);
    await shot(app, scheme, "05-home-scrolled", 400);
    await app.scroll("id:home", -500);
    // A confirmed write: pending, then the device's report.
    await app.press("role:tab[通透]");
    await shot(app, scheme, "06-write-pending", 0);
    await app.waitFor("id:write-noiseMode-confirmed", { timeout: 8000 });
    await shot(app, scheme, "07-write-confirmed", 300);
    // A mismatch: the device reports another preset.
    await app.press("role:tab[摇滚]");
    await app.waitFor("id:write-eqPreset-mismatch", { timeout: 8000 });
    await shot(app, scheme, "08-write-mismatch", 300);
    // Unconfirmed: nothing came back.
    await app.press("id:game-mode");
    await app.waitFor("id:write-gameMode-unconfirmed", { timeout: 8000 });
    await app.scroll("id:home", 500);
    await shot(app, scheme, "09-write-unconfirmed", 400);
    await app.press("role:tab[更多设置]");
    await app.waitFor("id:more");
    await shot(app, scheme, "10-more", 500);
    await app.scroll("id:more", 520);
    await shot(app, scheme, "11-more-scrolled", 400);
    await app.scroll("id:more", -520);
    await app.press("label:左耳 单击");
    await shot(app, scheme, "12-select-open", 500);
    await app.keyboard.press("escape");
    await app.press("role:tab[诊断]");
    await app.waitFor("id:diagnostics");
    await shot(app, scheme, "13-diagnostics-levels", 500);
    await app.press("role:tab[原始报文]");
    await app.waitFor("id:log");
    await shot(app, scheme, "14-diagnostics-log", 500);
    await app.press("role:tab[主页]");
    await app.press("id:device-menu-button");
    console.log(scheme, "menu open:", app.shows("id:menu-refresh"));
    await shot(app, scheme, "15-device-menu", 500);
    await app.keyboard.press("escape");
    await app.wait(300);
    console.log(scheme, "menu after Escape:", app.shows("id:menu-refresh"));
    await app.press("id:device-menu-button");
    await app.press("id:menu-disconnect");
    await app.waitFor("id:devices");
    expect(app.shows("id:devices")).toBe(true);
  }, 240000);

  test(`a model with custom EQ and only static capabilities, ${scheme}`, async () => {
    const app = await open("../Preview.tsx", { colorScheme: scheme, width: 460, height: 800 });
    await app.waitFor("id:list", { timeout: 15000 });
    await toDevice(app, "CERAMICS-MK2", "list");
    await shot(app, scheme, "20-mk2-home", 700);
    await app.scroll("id:home", 600);
    await shot(app, scheme, "21-mk2-home-scrolled", 400);
    await app.scroll("id:home", 600);
    await shot(app, scheme, "22-mk2-home-end", 400);
  }, 240000);

  test(`english, ${scheme}`, async () => {
    const app = await open("../Preview.tsx", { colorScheme: scheme, width: 460, height: 800 });
    await app.waitFor("id:list", { timeout: 15000 });
    await app.press("id:language-menu");
    await app.press("id:language-en");
    await app.waitFor("text:Nearby devices");
    await shot(app, scheme, "30-en-devices", 600);
    await app.press("text:EarFeel-i5");
    await app.waitFor("text:Loaded", { timeout: 15000 });
    await shot(app, scheme, "31-en-home", 700);
  }, 240000);
}
