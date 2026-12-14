import { expect, it } from "vitest";
import { backupTime, dateOf, sizeOf } from "./words";

it("a backup is named by its time", () => {
  expect(backupTime("2026-12-13T21-03-11-123Z.openhome")).toBe(dateOf("2026-12-13T21:03:11Z"));
  expect(backupTime("mine.openhome")).toBe("mine.openhome");
});

it("a size is short", () => {
  expect([0, 999, 1500, 12_400_000].map(sizeOf)).toEqual(["0 B", "999 B", "1.5 KB", "12 MB"]);
});
