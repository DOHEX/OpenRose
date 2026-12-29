import { expect, test } from "nsh/test";
import type { LogLine } from "openrose";
import { byteLength, formatHexBytes, formatRowTime, formatWallTime, matchesLogQuery } from "./logFormat";
import { logLineText } from "../state/report";

const sampleLine = (over: Partial<LogLine> = {}): LogLine => ({
  seq: 1,
  atMs: 450,
  wallMs: new Date(2026, 11, 25, 9, 5, 7, 42).getTime(),
  kind: "rx",
  hex: "09ff00010a",
  note: "Battery L:90% R:85%",
  sessionStart: null,
  ...over,
});

test("formatHexBytes groups bytes in lowercase and byteLength counts them", () => {
  expect(formatHexBytes("")).toBe("");
  expect(formatHexBytes("09FF0001")).toBe("09 ff 00 01");
  expect(byteLength("09ff0001")).toBe(4);
  expect(byteLength("")).toBe(0);
});

test("formatRowTime scales from ms to seconds and minutes, and falls back to wall time before a session", () => {
  const wall = new Date(2026, 11, 25, 9, 5, 7, 42).getTime();
  expect(formatRowTime(0, wall)).toBe("+0 ms");
  expect(formatRowTime(450, wall)).toBe("+450 ms");
  expect(formatRowTime(12_400, wall)).toBe("+12.4 s");
  expect(formatRowTime(125_000, wall)).toBe("+2m 05s");
  expect(formatRowTime(null, wall)).toBe("09:05:07");
  expect(formatWallTime(wall, true)).toBe("09:05:07.042");
  expect(formatWallTime(0, true)).toBe("—");
});

test("matchesLogQuery matches spaced hex, compact hex, decoded notes, and kind labels", () => {
  const line = sampleLine();
  expect(matchesLogQuery(line, "", "RX")).toBe(true);
  expect(matchesLogQuery(line, "09 ff 00", "RX")).toBe(true);
  expect(matchesLogQuery(line, "09FF00", "RX")).toBe(true);
  expect(matchesLogQuery(line, "battery", "RX")).toBe(true);
  expect(matchesLogQuery(line, "rx", "RX")).toBe(true);
  expect(matchesLogQuery(line, "anc", "RX")).toBe(false);
});

test("logLineText formats frame lines and non-frame lines without stray spaces", () => {
  const frame = sampleLine();
  expect(logLineText(frame)).toBe("+450ms rx 09ff00010a # Battery L:90% R:85%");
  const handoff = sampleLine({
    atMs: null,
    kind: "handoff",
    hex: "",
    note: "Switched here from Xiaomi 14",
  });
  expect(logLineText(handoff)).toBe("09:05:07.042 handoff # Switched here from Xiaomi 14");
});
