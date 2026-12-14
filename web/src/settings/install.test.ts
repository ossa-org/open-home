import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { Choices, Found } from "../types";
import { install } from "./install";

const found = { ticket: "t", manifest: { id: "lamps", version: "2" } } as Found;
const choices = {} as Choices;
const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status });

beforeEach(() => {
  vi.useFakeTimers();
  vi.stubGlobal("window", { setTimeout });
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

function portal(...answers: (Response | "away")[]) {
  const asked: string[] = [];
  vi.stubGlobal("fetch", async (path: string, { method }: RequestInit) => {
    asked.push(`${method} ${path}`);
    const answer = answers.shift();
    if (answer === undefined || answer === "away") {
      throw new TypeError("away");
    }
    return answer;
  });
  return asked;
}

async function run() {
  const done = install(found, choices).then(
    () => "done",
    (error: Error) => error.message,
  );
  await vi.advanceTimersByTimeAsync(10_000);
  return done;
}

test("a portal that finished by itself is not asked twice", async () => {
  const asked = portal("away", "away", json({}), json({ manifest: { version: "2" } }));
  expect(await run()).toBe("done");
  expect(asked.filter((one) => one.startsWith("POST"))).toHaveLength(1);
});

test("a portal that went down before it began is asked again", async () => {
  const asked = portal("away", json({}), json({ message: "no" }, 404), json({ id: "lamps" }));
  expect(await run()).toBe("done");
  expect(asked.filter((one) => one.startsWith("POST"))).toHaveLength(2);
});

test("a refusal is shown and not asked again", async () => {
  const asked = portal(json({ message: "it does not fit" }, 400));
  expect(await run()).toBe("it does not fit");
  expect(asked).toHaveLength(1);
});
