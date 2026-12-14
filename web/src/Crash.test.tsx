import { render, screen } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { Crash } from "./Crash";

it("offers a way back from a screen that broke", () => {
  vi.spyOn(console, "error").mockImplementation(() => undefined);
  const Broken = () => {
    throw new Error("broken");
  };
  render(
    <Crash>
      <Broken />
    </Crash>,
  );
  expect(screen.getByRole("button", { name: "Reload" })).toBeDefined();
});
