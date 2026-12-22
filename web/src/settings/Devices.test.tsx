import { fireEvent, waitFor, within } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { ALA, openHome, type Opened } from "../testing/portal";
import type { Device } from "../types";

const PASSWORD = "correct horse battery";
const now = () => Date.now() / 1000;
const press = (home: Opened, name: string | RegExp) => home.user.click(home.getByRole("button", { name }));
const inDialog = (home: Opened) => within(home.getByRole("dialog"));
const device = (name: string, more: Partial<Device> = {}): Device => ({ id: name.toLowerCase(), name, level: "view", added: now(), used: now(), ...more });
const open = async (home: Opened) => {
  await press(home, "Add device");
  await waitFor(() => expect(home.state.pairing.isOpen).toBe(true));
};
const typeIn = (home: Opened, label: string, text: string) => home.user.type(inDialog(home).getByLabelText(label), text);
const cancel = (home: Opened) => fireEvent(home.getByRole("dialog"), new Event("cancel", { cancelable: true }));

it("lists the devices with what each may do and when it was used, and nothing more when there are none", async () => {
  const home = await openHome({ devices: [device("Pocket", { level: "control" }), device("Ala phone", { used: now() - 2 * 86_400 })] }, "/settings/account");
  const pocket = await home.findByRole("button", { name: /^Pocket/ });
  expect(pocket.textContent).toBe("PocketUseNow");
  expect(home.getByRole("button", { name: /^Ala phone/ }).textContent).toMatch(/^Ala phoneSee/);
  expect(home.getByRole("button", { name: /^Ala phone/ }).textContent).toMatch(/2 days ago$/);
  home.getByRole("button", { name: "Add device" });
});

it("shows the shape of the list while it is read and the reason when it cannot be", async () => {
  const slow = await openHome({ devicesRead: "slow" }, "/settings/account");
  await slow.findByText("Devices");
  expect(slow.queryByRole("button", { name: "Add device" })).toBeNull();
  slow.unmount();

  const gone = await openHome({ devicesRead: "gone" }, "/settings/account");
  await gone.findByText("The devices cannot be read");
  expect(gone.queryByRole("button", { name: "Add device" })).toBeNull();
});

it("adds a device with the code that it shows, as typed, and says its name", async () => {
  const home = await openHome({}, "/settings/account");
  await open(home);
  expect(inDialog(home).getByPlaceholderText("Code on the device screen")).toBeTruthy();
  expect(inDialog(home).getByRole("button", { name: "Add" })).toHaveProperty("disabled", true);
  expect(document.activeElement).toBe(inDialog(home).getByLabelText("Code"));
  await home.user.keyboard("7k4m2p");
  expect(inDialog(home).getByLabelText("Code")).toHaveProperty("value", "7K4 M2P");
  expect(inDialog(home).getByRole("button", { name: "See" }).getAttribute("aria-pressed")).toBe("true");
  await press(home, "Use");
  await typeIn(home, "Current password", PASSWORD);
  await press(home, "Add");
  await home.findByText("Pocket added");
  expect(home.last("POST", "devices")).toEqual({ code: "7K4M2P", level: "control", password: PASSWORD });
  expect(home.queryByRole("dialog")).toBeNull();
  expect((await home.findByRole("button", { name: /^Pocket/ })).textContent).toBe("PocketUseNow");
});

it("takes a pasted code in any form", async () => {
  const home = await openHome({}, "/settings/account");
  await open(home);
  await home.user.click(inDialog(home).getByLabelText("Code"));
  await home.user.paste(" 7k4-m2p\n");
  expect(inDialog(home).getByLabelText("Code")).toHaveProperty("value", "7K4 M2P");
  await home.user.clear(inDialog(home).getByLabelText("Code"));
  await home.user.paste("7K4 M2P and more");
  expect(inDialog(home).getByLabelText("Code")).toHaveProperty("value", "7K4 M2P");
});

it("keeps what was typed and goes to the code when it is wrong", async () => {
  const home = await openHome({}, "/settings/account");
  await open(home);
  await home.user.keyboard("AAAAAA");
  await typeIn(home, "Current password", PASSWORD);
  await home.user.keyboard("{Enter}");
  expect((await inDialog(home).findByRole("alert")).textContent).toBe("This code is not right");
  expect(document.activeElement).toBe(inDialog(home).getByLabelText("Code"));
  expect(inDialog(home).getByLabelText("Code")).toHaveProperty("value", "AAA AAA");
  expect(inDialog(home).getByLabelText("Current password")).toHaveProperty("value", PASSWORD);
  await home.user.type(inDialog(home).getByLabelText("Code"), "{Backspace}");
  expect(inDialog(home).getByRole("alert").textContent).toBe("");
  expect(home.state.devices).toEqual([]);
});

it("keeps what was typed and goes to the password when it is wrong", async () => {
  const home = await openHome({}, "/settings/account");
  await open(home);
  await home.user.keyboard("7K4M2P");
  await typeIn(home, "Current password", "nine yellow boats");
  await press(home, "Add");
  expect((await inDialog(home).findByRole("alert")).textContent).toBe("Wrong current password");
  expect(document.activeElement).toBe(inDialog(home).getByLabelText("Current password"));
  expect(inDialog(home).getByLabelText("Code")).toHaveProperty("value", "7K4 M2P");

  home.refuses("post", "devices", 503, "too many attempts, try again later");
  await press(home, "Add");
  expect((await inDialog(home).findByText("Too many attempts, try again later")).tagName).toBe("P");
});

it("says what the person gets from the words of the portal in their language", async () => {
  const home = await openHome({ me: { ...ALA, language: "pl" } }, "/settings/account");
  await home.findByRole("button", { name: "Dodaj urządzenie" });
  await press(home, "Dodaj urządzenie");
  await waitFor(() => expect(home.state.pairing.isOpen).toBe(true));
  home.refuses("post", "devices", 403, "nobody is adding a device");
  await home.user.keyboard("7K4M2P");
  await typeIn(home, "Obecne hasło", PASSWORD);
  await press(home, "Dodaj");
  await inDialog(home).findByText("Nikt nie dodaje urządzenia");
});

it.each([-3600, 86_400])("keeps the window open every minute whatever it says about its end (%s s)", async (seconds) => {
  const home = await openHome({ pairing: { isOpen: false, opened: 0, seconds, code: "7K4M2P", name: "Pocket" } }, "/settings/account");
  vi.useFakeTimers({ toFake: ["setInterval", "clearInterval"] });
  try {
    await open(home);
    expect(home.state.pairing.opened).toBe(1);
    await vi.advanceTimersByTimeAsync(59_000);
    expect(home.state.pairing.opened).toBe(1);
    await vi.advanceTimersByTimeAsync(1000);
    await vi.waitFor(() => expect(home.state.pairing.opened).toBe(2));
    await vi.advanceTimersByTimeAsync(60_000);
    await vi.waitFor(() => expect(home.state.pairing.opened).toBe(3));
    await new Promise((wait) => setTimeout(wait, 200));
    expect(home.state.pairing.opened).toBe(3);
  } finally {
    vi.useRealTimers();
  }
});

it("closes the window by Escape and by Cancel, and does not open it again", async () => {
  const home = await openHome({}, "/settings/account");
  await open(home);
  cancel(home);
  await waitFor(() => expect(home.state.pairing.isOpen).toBe(false));
  expect(home.queryByRole("dialog")).toBeNull();
  await open(home);
  await home.user.click(inDialog(home).getByRole("button", { name: "Cancel" }));
  await waitFor(() => expect(home.state.pairing.isOpen).toBe(false));
  expect(home.state.pairing.opened).toBe(2);
});

it("closes the window when the page is left, with a request that outlives the page", async () => {
  const home = await openHome({}, "/settings/account");
  const fetched = vi.spyOn(globalThis, "fetch");
  await open(home);
  window.dispatchEvent(new Event("pagehide"));
  await waitFor(() => expect(home.state.pairing.isOpen).toBe(false));
  const [, init] = fetched.mock.calls.find(([address, one]) => String(address).endsWith("/api/devices/window") && one?.method === "DELETE" && one.keepalive) ?? [];
  expect(init?.keepalive).toBe(true);
});

it("keeps the caret where it was while the code is edited in the middle", async () => {
  const home = await openHome({}, "/settings/account");
  await open(home);
  const code = inDialog(home).getByLabelText("Code") as HTMLInputElement;
  await home.user.type(code, "7K4M2P");
  code.setSelectionRange(2, 2);
  await home.user.keyboard("{Backspace}");
  expect(code.value).toBe("74M 2P");
  expect(code.selectionStart).toBe(1);
  await home.user.keyboard("A");
  expect(code.value).toBe("7A4 M2P");
  expect(code.selectionStart).toBe(2);
});

it("tells when the window cannot be opened", async () => {
  const home = await openHome({}, "/settings/account");
  home.refuses("post", "devices/window", 503, "too many attempts, try again later");
  await press(home, "Add device");
  await home.findByText("Too many attempts, try again later");
});

it("removes a device after a question, and keeps it when the question is declined or refused", async () => {
  const long = "A very long name of a device that a person gave it, without any spaces: " + "x".repeat(60);
  const home = await openHome({ devices: [device("Pocket"), device(long)] }, "/settings/account");
  await press(home, /^Pocket/);
  expect(inDialog(home).getByRole("button", { name: "Remove" }).className).toContain("bg-danger");
  await home.user.click(inDialog(home).getByRole("button", { name: "Cancel" }));
  expect(home.state.devices).toHaveLength(2);

  home.refuses("delete", "devices/:id", 404, "there is no such device");
  await press(home, /^Pocket/);
  await home.user.click(inDialog(home).getByRole("button", { name: "Remove" }));
  await inDialog(home).findByText("There is no such device");
  cancel(home);

  expect(home.getByRole("button", { name: /^Pocket/ })).toBeTruthy();
  expect(home.getByRole("button", { name: new RegExp(`^${long.slice(0, 20)}`) }).textContent).toContain(long);
});

it("shows only the start of a long name with the whole one as its title", async () => {
  const long = "x".repeat(40);
  const home = await openHome({ devices: [device(long)] }, "/settings/account");
  const name = await home.findByTitle(long);
  expect(name.className).toContain("truncate");
});

it("offers no more devices when a person has 20, and says so in its place", async () => {
  const devices = Array.from({ length: 20 }, (_, at) => device(`Device ${at}`));
  const home = await openHome({ devices }, "/settings/account");
  expect(await home.findByText("A person can have 20 devices")).toBeTruthy();
  expect(home.queryByRole("button", { name: "Add device" })).toBeNull();
});

it("gives the focus back to what opened a dialog, and to the action after a removal", async () => {
  const home = await openHome({ devices: [device("Pocket")] }, "/settings/account");
  const row = await home.findByRole("button", { name: /^Pocket/ });
  await home.user.click(row);
  cancel(home);
  await waitFor(() => expect(document.activeElement).toBe(row));
  const add = home.getByRole("button", { name: "Add device" });
  await home.user.click(add);
  await home.user.click(inDialog(home).getByRole("button", { name: "Cancel" }));
  await waitFor(() => expect(document.activeElement).toBe(add));
  await home.user.click(row);
  await home.user.click(inDialog(home).getByRole("button", { name: "Remove" }));
  await waitFor(() => expect(home.queryByRole("button", { name: /^Pocket/ })).toBeNull());
  await waitFor(() => expect(document.activeElement).toBe(home.getByRole("button", { name: "Add device" })));
});

it("removes a device", async () => {
  const home = await openHome({ devices: [device("Pocket"), device("Panel")] }, "/settings/account");
  await press(home, /^Pocket/);
  await home.user.click(inDialog(home).getByRole("button", { name: "Remove" }));
  await waitFor(() => expect(home.state.devices.map(({ name }) => name)).toEqual(["Panel"]));
  await waitFor(() => expect(home.queryByRole("button", { name: /^Pocket/ })).toBeNull());
  expect(home.queryByRole("dialog")).toBeNull();
});
