import { expect, it } from "vitest";
import { THEMES, wear } from ".";

const bar = (scheme: string) => document.querySelector(`meta[media*="${scheme}"]`)?.getAttribute("content");

it("colours the edge of the system like the bar under it", () => {
  document.head.innerHTML = ["light", "dark"]
    .map((scheme) => `<meta name="theme-color" content="" media="(prefers-color-scheme: ${scheme})" />`)
    .join("");
  wear({ theme: "plum", mode: "system" });
  expect([bar("light"), bar("dark")]).toEqual([THEMES.plum.light.side, THEMES.plum.dark.side]);
  wear({ theme: "plum", mode: "dark" });
  expect([bar("light"), bar("dark")]).toEqual([THEMES.plum.dark.side, THEMES.plum.dark.side]);
});
