import { describe, expect, it } from "vitest";
import { barsOf, isEnough } from "./strength";

describe("the bars of a password", () => {
  it("are empty without one and never when there is one", () => {
    expect(barsOf("", 4)).toBe(0);
    expect(barsOf("a", 0)).toBe(1);
  });

  it("are not enough for a short one", () => {
    expect(isEnough(barsOf("kT9#vLq2", 4))).toBe(false);
    expect(isEnough(barsOf("kT9#vLq2xW", 3))).toBe(true);
  });
});
