import { render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { PluginFrame } from "./PluginFrame";

const touched = (isActive: boolean) =>
  Object.defineProperty(navigator, "userActivation", { value: { isActive }, configurable: true });
const say = (data: unknown, source: Window | null) => window.dispatchEvent(new MessageEvent("message", { data, source }));

afterEach(() => Reflect.deleteProperty(navigator, "userActivation"));

it("opens the thing of a widget only after a touch, and only when its own page asks", () => {
  const onOpen = vi.fn();
  render(<PluginFrame title="Robot" onOpen={onOpen} />);
  const contentWindow = { postMessage: vi.fn() } as unknown as Window;
  Object.defineProperty(screen.getByTitle("Robot"), "contentWindow", { value: contentWindow });
  const ask = { openHome: 1, open: true };

  touched(false);
  say(ask, contentWindow);
  touched(true);
  say(ask, window);
  say(ask, null);
  say({ openHome: 1 }, contentWindow);
  say("open", contentWindow);
  expect(onOpen).not.toHaveBeenCalled();

  say(ask, contentWindow);
  expect(onOpen).toHaveBeenCalledOnce();
});
