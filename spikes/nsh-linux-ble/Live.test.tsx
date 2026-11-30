// Not stubbed: the headless runner links the real nshm, so this drives
// App.tsx -> I5.readBattery() -> btleplug on this machine's BlueZ.
// Passes with either a battery line or the native error text; the test only
// asserts the round trip completed and prints which it was.
import { expect, open, test } from "nsh/test";

test("real native call round trip", async () => {
  const app = await open("./App.tsx");
  await app.press("Read battery");
  await app.waitUntil(
    () => app.texts().some((t) => t.startsWith("Battery:") || t.startsWith("Error:")),
    { timeout: 120000 },
  );
  const line = app.texts().find((t) => t.startsWith("Battery:") || t.startsWith("Error:"));
  console.log("RESULT:", line);
  expect(line).toBeDefined();
}, 150000);
