// Headless test of the screen with the native BLE call stubbed (no hardware):
// `open(..., { modules })` replaces the nshm export, see mixed.md "Tests on both sides".
import { expect, open, test } from "nsh/test";

test("shows the battery the native call resolves with", async () => {
  const app = await open("./App.tsx", {
    modules: {
      "nsh-linux-ble-native": {
        "I5.readBattery": async () => ({
          left: 100, right: 98, case: null, leftCharging: false, rightCharging: false,
          rawHex: "09ff00000101011100000164620000ffe2", address: "D1:02:03:04:14:87",
          foundVia: "advertisement", reconnects: 0, summary: "L 100% R 98% case -",
        }),
      },
    },
  });
  expect(app.texts()).toContain("Not read yet");
  await app.press("Read battery");
  await app.waitFor("Battery: L 100% R 98% case - (via advertisement, D1:02:03:04:14:87)");
});

test("shows the native error", async () => {
  const app = await open("./App.tsx", {
    modules: {
      "nsh-linux-ble-native": {
        "I5.readBattery": async () => { throw new Error("no i5 seen"); },
      },
    },
  });
  await app.press("Read battery");
  await app.waitFor("Error: Error: no i5 seen");
});
