// The `ui` gallery in a real window: `nsh test .live/gallery.test.tsx --target linux` from `app/`.
import { expect, open, test } from "nsh/test";

for (const scheme of ["light", "dark"] as const) {
  test(`gallery, ${scheme}`, async () => {
    const app = await open("../Gallery.tsx", { colorScheme: scheme, width: 460, height: 800 });
    await app.waitFor("id:gallery", { timeout: 15000 });
    for (const [i, offset] of [0, 600, 600, 600].entries()) {
      if (offset) await app.scroll("id:gallery", offset);
      await app.wait(450);
      await app.screenshot(`.live/shots/${scheme}/40-gallery-${i + 1}.png`);
    }
    expect(app.shows("id:gallery")).toBe(true);
  }, 120000);
}
