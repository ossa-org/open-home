import { afterEach, expect, it, vi } from "vitest";
import { degrees, measureIn, read, typed } from "./degrees";

afterEach(() => {
  vi.restoreAllMocks();
  measureIn("celsius");
});

it("converts temperatures both ways and nothing else", () => {
  measureIn("fahrenheit");
  expect(read(-40, "°C")).toEqual([-40, "°F"]);
  expect(read(100, "°C")).toEqual([212, "°F"]);
  expect(read(70, "°F")).toEqual([70, "°F"]);
  expect(read(60, "%")).toEqual([60, "%"]);
  expect(typed(70, "°C")).toBe(21.1);
  expect(typed(70, "%")).toBe(70);
  measureIn("celsius");
  expect(read(212, "°F")).toEqual([100, "°C"]);
  expect(typed(21, "°F")).toBe(69.8);
  expect(typed(21, "°C")).toBe(21);
});

it("starts with Fahrenheit only where the language and the clock are American", () => {
  const at = (language: string, timeZone: string) => {
    vi.spyOn(navigator, "language", "get").mockReturnValue(language);
    vi.spyOn(Intl.DateTimeFormat.prototype, "resolvedOptions").mockReturnValue({ timeZone } as Intl.ResolvedDateTimeFormatOptions);
    measureIn(null);
    return degrees();
  };
  expect(at("en-US", "America/Chicago")).toBe("fahrenheit");
  expect(at("en-US", "Europe/Warsaw")).toBe("celsius");
  expect(at("fr-CA", "America/Toronto")).toBe("celsius");
  expect(localStorage.getItem("degrees")).toBeNull();
});
