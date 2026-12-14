import { describe, expect, it } from "vitest";
import type { Me } from "../types";
import { noticeFor } from "./notices";

const me: Me = { id: "a", name: "Ala", admin: true, language: null, look: null, degrees: null, hidden: [], weak: false, guarded: true };

describe("a notice", () => {
  it("is not there when all is well", () => {
    expect(noticeFor(me)).toBeUndefined();
    expect(noticeFor({ ...me, admin: false, guarded: false })).toBeUndefined();
  });

  it("is the worst one, and then the next", () => {
    const bad: Me = { ...me, weak: true, guarded: false };
    expect(noticeFor(bad)).toBe("password");
    expect(noticeFor({ ...bad, hidden: ["password"] })).toBe("protection");
    expect(noticeFor({ ...bad, hidden: ["password", "protection"] })).toBeUndefined();
  });
});
