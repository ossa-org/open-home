import { beforeEach, describe, expect, it, vi } from "vitest";
import { COLOURS, lastLook, THEMES, wear, type Palette } from ".";

const channels = (colour: string) => [1, 3, 5].map((at) => parseInt(colour.slice(at, at + 2), 16));

const mixed = (colour: string, share: number, below: string) => {
  const [over, under] = [channels(colour), channels(below)];
  const mix = over.map((value, at) => Math.round(value * share + under[at] * (1 - share)));
  return `#${mix.map((value) => value.toString(16).padStart(2, "0")).join("")}`;
};

const brightness = (colour: string) => {
  const [red, green, blue] = channels(colour)
    .map((value) => value / 255)
    .map((value) => (value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4));
  return 0.2126 * red + 0.7152 * green + 0.0722 * blue;
};

const contrast = (one: string, other: string) => {
  const [low, high] = [brightness(one), brightness(other)].sort((a, b) => a - b);
  return (high + 0.05) / (low + 0.05);
};

const palettes = Object.entries(THEMES).flatMap(([id, theme]): [string, Palette][] => [
  [`${id} light`, theme.light],
  [`${id} dark`, theme.dark],
]);

describe.each(palettes)("the colours of %s", (_, palette) => {
  it("are all there", () => {
    expect(Object.keys(palette)).toEqual([...COLOURS]);
    expect(Object.values(palette).filter((colour) => !/^#[0-9a-f]{6}$/.test(colour))).toEqual([]);
  });

  it("can be read", () => {
    const { ink, paper, tile, side, menu, accent, signal, danger, active, energy } = palette;
    for (const below of [paper, tile, side, menu]) {
      expect(contrast(mixed(ink, 0.88, below), below)).toBeGreaterThan(7);
      expect(contrast(mixed(ink, 0.62, below), below)).toBeGreaterThan(4.5);
      expect(contrast(signal, below)).toBeGreaterThan(4.5);
      expect(contrast(danger, below)).toBeGreaterThan(4.5);
      expect(contrast(active, below)).toBeGreaterThan(3);
      expect(contrast(energy, below)).toBeGreaterThan(3);
    }
    expect(contrast(accent, paper)).toBeGreaterThan(4.5);
  });
});

describe("a look", () => {
  const kept = new Map<string, string>();
  const style = { cssText: "" };

  beforeEach(() => {
    kept.clear();
    vi.stubGlobal("document", { documentElement: { style }, querySelector: () => null });
    vi.stubGlobal("localStorage", {
      getItem: (key: string) => kept.get(key) ?? null,
      setItem: (key: string, value: string) => void kept.set(key, value),
    });
  });

  it("is there again after a restart", () => {
    wear({ theme: "fjord", mode: "dark" });
    expect(lastLook()).toEqual({ theme: "fjord", mode: "dark" });
    expect(style.cssText).toContain("color-scheme: dark;");
    expect(kept.get("look-style")).toBe(style.cssText);
  });

  it("gives way to the first one when its theme is gone", () => {
    wear({ theme: "toString", mode: "dark" });
    expect(lastLook()).toEqual({ theme: "graphite", mode: "dark" });
    kept.set("look", "{");
    expect(lastLook()).toEqual({ theme: "graphite", mode: "system" });
  });
});
