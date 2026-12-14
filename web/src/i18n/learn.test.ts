import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { heard, learn, speak } from ".";

beforeEach(() => {
  vi.stubGlobal("document", { documentElement: {} });
  vi.stubGlobal("localStorage", { setItem: () => undefined });
});

afterEach(async () => {
  await speak("en");
  vi.unstubAllGlobals();
});

it("learns the words of a plugin and leaves the ones it has", async () => {
  await speak("pl");
  learn("pl", { Cleaning: "Sprząta", Cancel: "Nie" });
  learn("pl", { Cleaning: "Myje", Mapping: "Tworzy mapę" });
  expect(heard("Cleaning")).toBe("Sprząta");
  expect(heard("Mapping")).toBe("Tworzy mapę");
  expect(heard("Cancel")).toBe("Anuluj");
});

it("takes nothing that is no list of words", async () => {
  await speak("de");
  learn("de", "<!doctype html>");
  learn("de", undefined);
  learn("de", { Docked: 4 });
  expect(heard("Docked")).toBe("Docked");
});
