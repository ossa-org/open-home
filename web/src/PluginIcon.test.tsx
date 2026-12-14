import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { PluginIcon } from "./PluginIcon";

const ADDRESS = "/api/plugins/open-robot/picture/icon.svg";

function show(...statuses: number[]) {
  const ask = vi.fn(async () => new Response(null, { status: statuses.shift() ?? 200 }));
  vi.stubGlobal("fetch", ask);
  const { container } = render(
    <QueryClientProvider client={new QueryClient()}>
      <PluginIcon plugin="open-robot" />
    </QueryClientProvider>,
  );
  return { ask, shape: () => container.querySelector<HTMLElement>("span[aria-hidden]"), container };
}

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

it("uses the icon of the plugin as a shape, so it takes the colour of the words", async () => {
  const { ask, shape, container } = show(200);
  await waitFor(() => expect(shape()).not.toBeNull());
  expect(ask).toHaveBeenCalledWith(ADDRESS);
  expect(shape()?.style.maskImage).toContain(ADDRESS);
  expect(container.querySelector("img")).toBeNull();
});

it("shows a piece of a puzzle for a plugin without an icon", async () => {
  const { ask, shape, container } = show(404);
  await waitFor(() => expect(ask).toHaveBeenCalled());
  expect(shape()).toBeNull();
  expect(container.querySelector("svg")).not.toBeNull();
});

it("asks again while the plugin is starting", async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  const { ask, shape } = show(503, 200);
  await vi.advanceTimersByTimeAsync(100);
  expect(shape()).toBeNull();
  await vi.advanceTimersByTimeAsync(3500);
  await waitFor(() => expect(shape()).not.toBeNull());
  expect(ask).toHaveBeenCalledTimes(2);
});
