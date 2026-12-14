import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { heard, LANGUAGES, speak, t } from ".";

type Words = { interface: Record<string, string>; server: Record<string, string> };

const all = import.meta.glob<Words>("./*.json", { import: "default", eager: true });
const code = import.meta.glob<string>(["../**/*.{ts,tsx}", "!../**/*.test.ts"], { query: "?raw", import: "default", eager: true });
const rust = import.meta.glob<string>("../../../crates/*/src/*.rs", { query: "?raw", import: "default", eager: true });
const others = Object.keys(LANGUAGES).filter((tag) => tag !== "en");
const used = new Set(
  Object.values(code).flatMap((text) => [...text.matchAll(/\b(?:t|word)\(\s*"([^"]+)"/g)].map(([, words]) => words)),
);
const plural = (words: string) => /^{{count}} /.test(words);
const gaps = (words: string) => [...words.matchAll(/{{(\w+)}}/g)].map(([, name]) => name.toLowerCase()).sort();

beforeEach(() => {
  vi.stubGlobal("document", { documentElement: {} });
  vi.stubGlobal("localStorage", { setItem: () => undefined });
});

afterEach(async () => {
  await speak("en");
  vi.unstubAllGlobals();
});

describe.each(others)("the words in %s", (tag) => {
  const words = all[`./${tag}.json`];

  it("are there for all that the interface says, and nothing more", () => {
    const kept = Object.keys(words.interface).map((one) => (plural(one) ? one.replace(/_\w+$/, "") : one));
    expect([...new Set(kept)].sort()).toEqual([...used].sort());
  });

  it("have every form of a number", () => {
    const forms = new Intl.PluralRules(tag).resolvedOptions().pluralCategories;
    for (const one of [...used].filter(plural)) {
      expect(forms.filter((form) => !(`${one}_${form}` in words.interface))).toEqual([]);
    }
  });

  it("keep the names inside and leave nothing empty", () => {
    for (const [key, text] of Object.entries({ ...words.interface, ...words.server })) {
      expect([key, gaps(text)]).toEqual([key, gaps(key)]);
      expect(text.trim()).not.toBe("");
    }
  });

  it("know the same messages of the portal as the others", () => {
    expect(Object.keys(words.server)).toEqual(Object.keys(all["./pl.json"].server));
  });
});

it("a message that is translated is one that the portal sends", () => {
  const said = Object.values(rust).join("\n").toLowerCase();
  const sentences = Object.keys(all["./pl.json"].server).filter((one) => one.split(" ").length > 3 && !one.includes("{{"));
  expect(sentences.filter((one) => !said.includes(one.toLowerCase()))).toEqual([]);
});

it("a language counts by its own rules", async () => {
  await speak("pl");
  expect([1, 3, 5].map((count) => t("{{count}} rules", { count }))).toEqual(["1 reguła", "3 reguły", "5 reguł"]);
  await speak("en");
  expect([1, 2].map((count) => t("{{count}} rules", { count }))).toEqual(["1 rule", "2 rules"]);
});

it("a message from the portal is found also with a name inside", async () => {
  await speak("pl");
  expect(heard("Wrong name or password")).toBe("Błędna nazwa lub hasło");
  expect(heard("Lamps 2.0.0 needs Open Home ^9, and this is 0.1.0")).toBe("Lamps 2.0.0 wymaga Open Home ^9, a to jest 0.1.0");
  expect(heard("Cleaning the kitchen")).toBe("Cleaning the kitchen");
});

it("a language nobody knows is English", async () => {
  await speak("xx");
  expect(t("Settings")).toBe("Settings");
});
