import { cleanup, render } from "@testing-library/react";
import { afterEach, expect, test } from "vitest";
import type { Shown } from "../types";
import { Disc } from "./Disc";

afterEach(cleanup);

const thermometer: Shown = {
  plugin: "weather",
  level: "view",
  thing: {
    id: "hall",
    title: "Hall",
    is: ["sensor"],
    properties: { temperature: { type: "number", unit: "°C" } },
    values: { temperature: 21.5 },
  },
};

test("a reading gets smaller letters in a small disc, so it does not run into the name", () => {
  const letters = (size: number, reading: string) => {
    const { getByText, unmount } = render(<Disc shown={thermometer} size={size} />);
    const px = Number.parseFloat(getByText(reading).style.fontSize);
    unmount();
    return px;
  };
  expect(letters(26, "22°")).toBeLessThan(13);
  expect(letters(78, "21.5°C")).toBeLessThan(20);
  expect(letters(112, "21.5°C")).toBe(22);
});
