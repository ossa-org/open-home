import { fireEvent, waitFor, within } from "@testing-library/react";
import { expect, it } from "vitest";
import { ALA, lamp, openHome, type Opened } from "../testing/portal";
import type { Board, Widget } from "../types";

const DESK = { plugin: "lamps", thing: "desk" };
const desk = () => lamp("desk", "Desk lamp");
const widget = (id: string, kind: string, config: object = {}, more: Partial<Widget> = {}): Widget => ({
  id,
  kind,
  size: "small",
  thing: kind === "heading" || kind === "button" ? undefined : DESK,
  config: config as Widget["config"],
  ...more,
});
const board = (...widgets: Widget[]): Board => ({ id: "home", name: "Home", widgets });
const open = (...widgets: Widget[]) => openHome({ things: [desk()], boards: [board(...widgets)] });
const saved = (home: Opened) => home.state.boards.find(({ id }) => id === "home");
const press = (home: Opened, name: string | RegExp) => home.user.click(home.getByRole("button", { name }));

it("shows every thing by itself and turns one on with a tap", async () => {
  const home = await openHome({ things: [desk(), lamp("wall", "Wall lamp", { available: false })] });
  const tap = await home.findByRole("switch", { name: "Desk lamp" });
  expect(home.queryByRole("switch", { name: "Wall lamp" })).toBeNull();
  await home.user.click(tap);
  await waitFor(() => expect(tap.getAttribute("aria-checked")).toBe("true"));
  expect(home.last("POST", "act")).toEqual({ ...DESK, do: { write: { property: "on", value: true } } });
});

it("puts the switch back and says why when the lamp refuses", async () => {
  const home = await openHome({ things: [desk()] });
  home.refuses("post", "act", 502, "the lamp is away");
  const tap = await home.findByRole("switch", { name: "Desk lamp" });
  await home.user.click(tap);
  await home.findByText("The lamp is away");
  expect(tap.getAttribute("aria-checked")).toBe("false");
});

it("follows what appears, changes and goes away", async () => {
  const home = await openHome({ things: [desk()] });
  await home.findByRole("switch", { name: "Desk lamp" });
  home.tell("thing", lamp("hall", "Hall lamp"));
  await home.findByRole("switch", { name: "Hall lamp" });
  home.tell("gone", DESK);
  await waitFor(() => expect(home.queryByRole("switch", { name: "Desk lamp" })).toBeNull());
});

it("shows everything about a thing and changes it there", async () => {
  const home = await openHome({ things: [desk()] });
  await home.user.click((await home.findAllByRole("button", { name: /^Desk lamp/ }))[0]);
  const sheet = within(home.getByRole("dialog"));
  fireEvent.change(sheet.getByRole("slider", { name: /^Brightness/ }), { target: { value: "80" } });
  await waitFor(() => expect(home.last("POST", "act")).toMatchObject({ do: { write: { property: "brightness", value: 80 } } }));
  await home.user.selectOptions(sheet.getByLabelText("Effect"), "Candle");
  await waitFor(() => expect(home.last("POST", "act")).toMatchObject({ do: { write: { value: "candle" } } }));
  await home.user.clear(sheet.getByLabelText("Label"));
  await home.user.type(sheet.getByLabelText("Label"), "Right{Enter}");
  await waitFor(() => expect(home.last("POST", "act")).toMatchObject({ do: { write: { property: "label", value: "Right" } } }));
  fireEvent.change(sheet.getByLabelText(/Hue/), { target: { value: "200" } });
  await waitFor(() => expect(home.last("POST", "act")).toMatchObject({ do: { write: { value: { hue: 200, saturation: 70 } } } }));
  fireEvent.change(sheet.getByLabelText(/Saturation/), { target: { value: "10" } });
  await waitFor(() => expect(home.last("POST", "act")).toMatchObject({ do: { write: { value: { saturation: 10 } } } }));

  await home.user.click(sheet.getByRole("button", { name: "Start" }));
  await waitFor(() => expect(home.last("POST", "act")).toMatchObject({ do: { call: { action: "start" } } }));
  await home.user.click(sheet.getByRole("button", { name: "Fade" }));
  const form = within(home.getByRole("dialog", { name: "Fade" }));
  await home.user.click(form.getByRole("button", { name: "Fade" }));
  await waitFor(() => expect(home.last("POST", "act")).toMatchObject({ do: { call: { action: "fade", input: { seconds: 1 } } } }));
  await press(home, "Close");
  expect(home.queryByRole("dialog")).toBeNull();
});

it("shows a choice by its title and no list or color in letters", async () => {
  const weather = lamp("garden", "Garden", {
    properties: {
      sky: { type: "string", title: "Sky", oneOf: [{ const: "fair", title: "Partly cloudy" }] },
      days: { type: "array", title: "Forecast" },
      shade: { type: "object", title: "Shade", means: "color", writable: true },
    },
    values: { sky: "fair", days: [{ low: -5 }], shade: { hue: 40, saturation: 70 } },
    actions: {},
  });
  const home = await openHome({ things: [{ ...weather, level: "view" }] });
  await home.user.click((await home.findAllByRole("button", { name: /^Garden/ }))[0]);
  const sheet = within(home.getByRole("dialog"));
  sheet.getByText("Partly cloudy");
  expect(sheet.queryByText("Forecast")).toBeNull();
  expect(sheet.queryByText("Shade")).toBeNull();
});

it("gives somebody who may only look no controls", async () => {
  const home = await openHome({ me: { ...ALA, admin: false }, things: [{ ...desk(), level: "view" }] });
  await home.user.click((await home.findAllByRole("button", { name: /^Desk lamp/ }))[0]);
  const sheet = within(home.getByRole("dialog"));
  expect(sheet.queryByRole("slider")).toBeNull();
  expect(sheet.queryByRole("button", { name: "Start" })).toBeNull();
});

it.each([
  ["Component", "card"],
  ["Button", "button"],
  ["Value", "value"],
  ["Group", "heading"],
])("adds a widget of the kind %s", async (offer, kind) => {
  const home = await openHome({ things: [desk()], boards: [board()] });
  await home.user.click(await home.findByRole("button", { name: "Add widget" }));
  await home.user.click(within(home.getByRole("dialog")).getByText(offer, { exact: true }));
  await press(home, "Add");
  await waitFor(() => expect(saved(home)?.widgets.map((one) => one.kind)).toEqual([kind]));
});

it("sets up a card: its size, its name, its tap and its buttons", async () => {
  const home = await open(widget("a", "card"));
  await press(home, /Edit dashboard/);
  fireEvent.keyDown(home.getByRole("button", { name: /Set up Desk lamp/ }), { key: "Enter" });
  await press(home, "Wide");
  await home.user.type(home.getByLabelText("Title"), "Reading");
  await home.user.selectOptions(home.getByLabelText("Tap"), "Blink");
  await home.user.click(home.getByLabelText("Button: Start"));
  await home.user.click(within(home.getByRole("dialog")).getByRole("button", { name: "Done" }));
  await waitFor(() =>
    expect(saved(home)?.widgets[0]).toMatchObject({ size: "wide", config: { title: "Reading", tap: "blink", actions: [] } }),
  );
  await press(home, "Done");
  await press(home, "Desk lamp");
  await waitFor(() => expect(home.last("POST", "act")).toMatchObject({ do: { call: { action: "blink" } } }));
});

it("shows one value, large, and locks it", async () => {
  const home = await open(widget("a", "value", { property: "brightness" }));
  const slider = await home.findByRole("slider");
  fireEvent.change(slider, { target: { value: "70" } });
  await waitFor(() => expect(home.last("POST", "act")).toMatchObject({ do: { write: { property: "brightness", value: 70 } } }));
  await press(home, /Edit dashboard/);
  fireEvent.keyDown(home.getByRole("button", { name: /Set up/ }), { key: " " });
  await home.user.click(home.getByLabelText("Editable"));
  await home.user.click(within(home.getByRole("dialog")).getByRole("button", { name: "Done" }));
  await waitFor(() => expect(home.queryByRole("slider")).toBeNull());
  expect(saved(home)?.widgets[0].config).toMatchObject({ locked: true });
});

it("turns a thing on from the value that says whether it is on", async () => {
  const home = await open(widget("a", "value", { property: "on" }));
  await home.user.click(await home.findByRole("switch"));
  await home.findByText("On");
});

it("does the steps of a button in order, after a question", async () => {
  const steps = [
    { ...DESK, property: "on", input: true },
    { ...DESK, action: "blink" },
  ];
  const home = await open(widget("a", "button", { title: "Evening", confirm: true, steps }, { size: "mini" }));
  await home.user.click(await home.findByRole("button", { name: /Evening/ }));
  expect(home.asked).toEqual([]);
  await press(home, "Start");
  await waitFor(() => expect(home.asked.map(({ body }) => (body as { do: object }).do)).toEqual([
    { write: { property: "on", value: true } },
    { call: { action: "blink", input: null } },
  ]));
});

it("stops a button at the step that fails", async () => {
  const steps = [{ ...DESK, action: "blink" }, { ...DESK, action: "start" }];
  const home = await open(widget("a", "button", { title: "Evening", steps }));
  home.refuses("post", "act", 500, "it broke");
  await home.user.click(await home.findByRole("button", { name: /Evening/ }));
  await home.findByText("It broke");
  expect(home.asked).toHaveLength(1);
});

it("sets up a button: steps, an icon and a question", async () => {
  const home = await open(widget("a", "button", { steps: [{ ...DESK, action: "blink" }] }));
  await press(home, /Edit dashboard/);
  fireEvent.keyDown(home.getByRole("button", { name: /Set up/ }), { key: "Enter" });
  await press(home, "Add action");
  const [, second] = home.getAllByLabelText("Action");
  await home.user.selectOptions(second, "Turn on or off");
  await home.user.click(home.getByLabelText("Turn on"));
  await press(home, "moon");
  await home.user.click(home.getByLabelText("Confirm first"));
  await home.user.click(home.getAllByRole("button", { name: "Remove" })[0]);
  await home.user.click(within(home.getByRole("dialog")).getByRole("button", { name: "Done" }));
  await waitFor(() => expect(saved(home)?.widgets[0].config).toMatchObject({ icon: "moon", confirm: true, steps: [{ property: "on", input: true }] }));
});

it("shows a page of a plugin and opens the whole one with a tap", async () => {
  const robot = lamp("desk", "Robot", {
    view: "/robots/desk",
    widgets: { map: { title: "Map", view: "/map", sizes: ["wide", "large"] } },
  });
  const home = await openHome({
    things: [robot],
    apps: [{ id: "lamps", name: "Lamps", view: true }],
    boards: [board(widget("a", "view", { view: "map" }, { size: "wide" }))],
  });
  const frame = await home.findByTitle("Robot, Map");
  expect(frame.getAttribute("src")).toContain("size=wide");
  await press(home, "Robot, Map");
  expect(window.location.pathname).toBe("/open/lamps/desk");
});

it("says what is gone and what is too new", async () => {
  const home = await open(
    widget("a", "card", {}, { thing: { plugin: "lamps", thing: "lost" } }),
    widget("b", "hologram"),
  );
  await home.findByText("Unavailable");
  await home.findByText("Update Open Home to see this");
});

it("moves with the arrow keys and with the hand, and removes", async () => {
  const home = await open(widget("a", "card"), widget("b", "value"));
  await press(home, /Edit dashboard/);
  const grip = () => home.getByRole("button", { name: /Set up Desk lamp/ });
  fireEvent.keyDown(grip(), { key: "ArrowRight" });
  await waitFor(() => expect(saved(home)?.widgets.find(({ id }) => id === "a")?.at?.x).toBeGreaterThan(0));
  const before = saved(home);

  const hand = { button: 0, pointerId: 1, pointerType: "mouse" };
  fireEvent.pointerDown(grip(), { ...hand, clientX: 10, clientY: 10 });
  fireEvent.pointerMove(grip(), { ...hand, clientX: 700, clientY: 12 });
  fireEvent.pointerUp(grip(), hand);
  await waitFor(() => expect(saved(home)).not.toEqual(before));

  await press(home, "Remove Desk lamp");
  await waitFor(() => expect(saved(home)?.widgets.map(({ id }) => id)).toEqual(["b"]));
});

it("gives a widget the next size with a tap on its corner", async () => {
  const home = await open(widget("a", "card"));
  await press(home, /Edit dashboard/);
  const corner = home.getByRole("button", { name: "Resize Desk lamp" });
  await home.user.click(corner);
  await waitFor(() => expect(saved(home)?.widgets[0].size).toBe("wide"));
});

it("renames a dashboard, and deletes it", async () => {
  const home = await openHome({ things: [desk()], boards: [{ id: "eve", name: "Evening", widgets: [] }] }, "/board/eve/edit");
  await home.user.click(await home.findByTitle("Rename"));
  await home.user.clear(home.getByLabelText("Name"));
  await home.user.type(home.getByLabelText("Name"), "Night");
  await press(home, "Save");
  await waitFor(() => expect(home.state.boards[0].name).toBe("Night"));
  await home.user.click(home.getByTitle("Rename"));
  await press(home, "Delete dashboard");
  await waitFor(() => expect(home.state.boards).toEqual([]));
  expect(window.location.pathname).toBe("/");
});

it("leads from an empty home to the first plugin, and from a new plugin to its page", async () => {
  const empty = await openHome();
  await empty.user.click(await empty.findByRole("link", { name: "Add first plugin" }));
  expect(window.location.pathname).toBe("/settings/plugins");
  empty.unmount();
  const waiting = await openHome({ apps: [{ id: "lamps", name: "Lamps", view: true }] });
  await waiting.findByRole("link", { name: "Set up Lamps" });
});

it("says what is not safe until it is hidden", async () => {
  const home = await openHome({ me: { ...ALA, hidden: [], weak: true } });
  await home.findByText("Your password is easy to guess");
  await press(home, "Hide");
  await home.findByText("Only a password protects your account");
  expect(home.getByRole("link", { name: "Set up" }).getAttribute("href")).toBe("/settings/account");
});
