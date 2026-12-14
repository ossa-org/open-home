import { fireEvent, waitFor, within } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { ALA, CODE, lamp, openHome, plugin, type Opened } from "../testing/portal";
import type { Found } from "../types";

const passkey = vi.hoisted(() => ({ startAuthentication: vi.fn(), startRegistration: vi.fn() }));
vi.mock("@simplewebauthn/browser", () => ({ browserSupportsWebAuthn: () => true, ...passkey }));

const PASSWORD = "correct horse battery";
const press = (home: Opened, name: string | RegExp) => home.user.click(home.getByRole("button", { name }));
const inDialog = (home: Opened) => within(home.getByRole("dialog"));
const confirm = (home: Opened, name: string) => home.user.click(inDialog(home).getByRole("button", { name }));
const file = (name: string, text = "x") => new File([text], name);
const found = (more: Partial<Found> = {}): Found => ({
  ticket: "t",
  manifest: { id: "lamps", name: "Lamps", version: "0.2.0", description: "Two lamps", view: false, uses: [{ is: "light", level: "control" }] },
  source: null,
  installed: null,
  ...more,
});

it("adds a person, changes the role, sets a password and removes", async () => {
  const home = await openHome({}, "/settings/people");
  await home.findByRole("button", { name: /^Ala/ });
  await press(home, "Add person");
  await home.user.type(inDialog(home).getByLabelText("Name"), "Olek");
  await home.user.type(inDialog(home).getByLabelText("Password"), "seven green bicycles");
  await confirm(home, "Add");
  await home.user.click(await home.findByRole("button", { name: /^Olek/ }));
  await home.user.selectOptions(inDialog(home).getByLabelText("Role"), "Administrator");
  await home.user.type(inDialog(home).getByLabelText("New password"), "nine yellow boats");
  await confirm(home, "Save");
  await waitFor(() => expect(home.state.people[1].role).toBe("administrator"));
  expect(home.last("PUT", "people/olek/password")).toEqual({ password: "nine yellow boats" });
  await home.user.click(await home.findByRole("button", { name: /^Olek/ }));
  await confirm(home, "Remove");
  await home.findByText("This account and its dashboards are deleted.");
  await confirm(home, "Remove");
  await waitFor(() => expect(home.state.people).toHaveLength(1));
});

it("lets nobody remove themselves, and resets somebody who lost the phone", async () => {
  const people = [
    { id: "ala", name: "Ala", role: "administrator", guarded: false },
    { id: "olek", name: "Olek", role: "family", guarded: true },
  ];
  const home = await openHome({ people }, "/settings/people");
  await home.user.click(await home.findByRole("button", { name: /^Ala/ }));
  expect(inDialog(home).getByRole("button", { name: "Remove" })).toHaveProperty("disabled", true);
  fireEvent(home.getByRole("dialog"), new Event("cancel", { cancelable: true }));
  await press(home, /^Olek/);
  await confirm(home, "Reset");
  await waitFor(() => expect(home.asked.at(-1)).toMatchObject({ method: "DELETE", path: "people/olek/protection" }));
});

it("says why a person was not added and keeps what was typed", async () => {
  const home = await openHome({}, "/settings/people");
  home.refuses("post", "people", 409, "the name is taken");
  await home.findByRole("button", { name: /^Ala/ });
  await press(home, "Add person");
  await home.user.type(inDialog(home).getByLabelText("Name"), "Ala");
  await home.user.type(inDialog(home).getByLabelText("Password"), "seven green bicycles");
  await confirm(home, "Add");
  await home.findByText("The name is taken");
  expect(inDialog(home).getByLabelText("Name")).toHaveProperty("value", "Ala");
});

it("makes a role out of rules, changes it and removes it", async () => {
  const home = await openHome({ things: [lamp("desk", "Desk lamp")], apps: [{ id: "lamps", name: "Lamps", view: false }] }, "/settings/people");
  await home.findByRole("button", { name: /^Family/ });
  await press(home, "Add role");
  await home.user.type(inDialog(home).getByLabelText("Name"), "Guest");
  await home.user.selectOptions(inDialog(home).getByLabelText("What"), "Kitchen");
  await home.user.selectOptions(inDialog(home).getByLabelText("Level"), "Use");
  await confirm(home, "Add rule");
  await home.user.click(inDialog(home).getAllByRole("button", { name: "Remove" })[1]);
  await confirm(home, "Save");
  await home.findByRole("button", { name: /^Guest/ });
  expect(home.last("POST", "roles")).toEqual({ name: "Guest", grants: [{ on: "area", area: "Kitchen", level: "control" }] });
  await press(home, /^Guest/);
  await confirm(home, "Save");
  await waitFor(() => expect(home.last("PUT", "roles/guest")).toBeDefined());
  await home.user.click(await home.findByRole("button", { name: /^Guest/ }));
  await home.user.click(inDialog(home).getAllByRole("button", { name: "Remove" }).at(-1)!);
  await waitFor(() => expect(home.state.roles).toHaveLength(2));
});

it("gets a plugin from the catalog, shows what it asks for and installs it", async () => {
  const offers = [{ id: "lamps", name: "Lamps", description: "Two lamps", source: "https://example.test/lamps" }];
  const home = await openHome({ offers }, "/settings/plugins");
  home.answers("post", "packages", found());
  await home.user.click(await home.findByRole("button", { name: "Get Lamps" }));
  const dialog = within(await home.findByRole("dialog"));
  dialog.getByText("Two lamps");
  dialog.getByText("Use");
  await home.user.selectOptions(await dialog.findByLabelText("Schedule"), "Every week");
  home.state.plugins = [plugin("lamps", "Lamps")];
  await confirm(home, "Install");
  await home.findByRole("switch", { name: "Lamps is on" });
  expect(home.last("POST", "packages")).toEqual({ source: "https://example.test/lamps" });
  expect(home.last("POST", "plugins")).toMatchObject({ ticket: "t", choices: { backupEvery: "week" } });
});

it("takes a package by its address, from a file and dropped on the window", async () => {
  const home = await openHome({}, "/settings/plugins");
  home.refuses("post", "packages", 422, "there is no package at this address");
  await home.user.type(await home.findByLabelText("Address of a repository"), "https://example.test/x");
  await press(home, "Get");
  await home.findByText("There is no package at this address");

  home.answers("post", "packages/file", found({ installed: "0.1.0" }));
  await home.user.upload(home.getByLabelText("Choose file"), file("lamps.tar.gz"));
  await home.findByText("0.1.0 → 0.2.0");
  await confirm(home, "Cancel");

  const carried = { types: ["Files"], files: [file("lamps.tar.gz")] };
  const drag = (name: string) => {
    const event = Object.assign(new Event(name, { bubbles: true, cancelable: true }), { dataTransfer: carried, relatedTarget: null });
    fireEvent(window, event);
  };
  drag("dragover");
  home.getByText("Drop the plugin here");
  drag("dragleave");
  expect(home.queryByText("Drop the plugin here")).toBeNull();
  drag("dragover");
  drag("drop");
  await home.findByRole("dialog", { name: "Lamps" });
});

it("lists what is installed with what each needs", async () => {
  const plugins = [
    plugin("a", "Alpha", { update: "0.2.0" }),
    plugin("b", "Beta", { health: { state: "failing" } }),
    plugin("c", "Gamma", { health: { state: "degraded" } }),
    plugin("d", "Delta", { health: { state: "starting" } }),
  ];
  const home = await openHome({ plugins }, "/settings/plugins");
  expect((await home.findByRole("link", { name: /Alpha/ })).textContent).toContain("Update available");
  expect(home.getByRole("link", { name: /Beta/ }).textContent).toContain("Failed to start");
  expect(home.getByRole("link", { name: /Gamma/ }).textContent).toContain("Not responding");
  expect(home.getByRole("link", { name: /Delta/ }).textContent).toContain("Starting");
  await home.findByText("All plugins are installed");
});

it("switches a plugin off, backs up, restores and tells its numbers", async () => {
  const backups = Array.from({ length: 7 }, (_, at) => ({ name: `2026-12-0${at + 1}T21-03-11-123Z.openhome`, bytes: 2400 }));
  const home = await openHome(
    {
      plugins: [plugin("lamps", "Lamps", { source: "https://example.test/lamps", health: { state: "running", reason: "two lamps" } })],
      backups,
      lines: [{ at: "2026-12-14T10:00:00Z", level: "INFO", text: "two lamps are ready" }],
      spans: [{ trace: "abcdef123", hop: 1, at: "2026-12-14T10:00:00Z", by: "Ala", thing: "desk", what: "on", millis: 3, outcome: "done" }],
    },
    "/settings/plugins/lamps",
  );
  await home.user.click(await home.findByRole("switch", { name: "Lamps is on" }));
  await waitFor(() => expect(home.state.plugins[0].enabled).toBe(false));
  await home.user.click(await home.findByRole("button", { name: "Back up now" }));
  await home.findByText("Backed up");
  await press(home, "Show all 7");
  await press(home, /7 Dec 2026|Dec 7, 2026/);
  await confirm(home, "Restore");
  await home.findByText("Restored");
  await press(home, "Check for updates");
  await home.findByText("Up to date");
  for (const part of ["Log", "Requests"]) {
    const details = home.getByText(part, { selector: "summary" }).closest("details") as HTMLDetailsElement;
    details.open = true;
    fireEvent(details, new Event("toggle"));
  }
  await home.findByText("two lamps are ready");
  await home.findByText(/Ala: desk/);
  await home.user.upload(home.getByLabelText("Import"), file("a.openhome"));
  await home.findByText("Imported");
  await home.user.selectOptions(home.getByLabelText("Keep"), "30 backups");
  await waitFor(() => expect(home.last("PUT", "plugins/lamps")).toMatchObject({ backupsKept: 30 }));
});

it("removes a plugin, also when the last backup fails, after a second question", async () => {
  const home = await openHome({ plugins: [plugin("lamps", "Lamps")] }, "/settings/plugins/lamps");
  home.refuses("delete", "plugins/lamps", 507, "the disk is full");
  await home.user.click(await home.findByRole("button", { name: "Remove Lamps" }));
  await confirm(home, "Remove");
  await home.findByText("Remove without backup?");
  home.answers("delete", "plugins/lamps", null);
  await confirm(home, "Remove anyway");
  await waitFor(() => expect(window.location.pathname).toBe("/settings/plugins"));
});

it("says that a plugin is not there", async () => {
  const home = await openHome({}, "/settings/plugins/lost");
  await home.findByText("There is no such plugin");
});

it("adds a database and a backup location, and removes one", async () => {
  const home = await openHome({}, "/settings/storage");
  await waitFor(() => expect(home.getByRole("button", { name: "Add database" })).toHaveProperty("disabled", false));
  home.refuses("post", "databases", 422, "nobody answers at this address");
  await press(home, "Add database");
  await home.user.click(inDialog(home).getByRole("button", { name: "Postgres" }));
  await home.user.type(inDialog(home).getByLabelText("Name"), "Big");
  await home.user.type(inDialog(home).getByLabelText("Address"), "postgres://host/db");
  await confirm(home, "Add");
  await home.findByText("Nobody answers at this address");
  expect(home.last("POST", "databases")).toEqual({ name: "Big", kind: "postgres", address: "postgres://host/db" });
  home.state.places = { ...home.state.places, databases: [...home.state.places.databases, { id: "big", name: "Big", kind: "postgres" }] };
  home.answers("post", "databases", null);
  await confirm(home, "Add");
  await home.user.click(await home.findByRole("button", { name: /^Big/ }));
  await confirm(home, "Remove");
  await waitFor(() => expect(home.asked.at(-1)).toMatchObject({ method: "DELETE", path: "databases/big" }));
  await home.user.upload(home.getByLabelText("Import"), file("people.openhome"));
  await home.findByText("Imported");
});

it("renews the certificate, and takes one of your own", async () => {
  const home = await openHome({}, "/settings/storage");
  await home.findByText("ECDSA");
  home.state.certificate = { ...home.state.certificate, until: Date.now() / 1000 + 86_400 };
  await press(home, "Renew");
  await confirm(home, "Renew");
  await home.findByText("Certificate renewed");
  await press(home, "Use your own");
  const use = inDialog(home).getByRole("button", { name: "Use" });
  expect(use).toHaveProperty("disabled", true);
  await home.user.upload(inDialog(home).getByLabelText(/^Certificate/, { selector: "input" }), file("chain.pem", "chain"));
  await home.user.upload(inDialog(home).getByLabelText(/^Key/, { selector: "input" }), file("key.pem", "key"));
  await home.user.click(use);
  await home.findByText("Certificate replaced");
  expect(home.last("PUT", "certificate")).toEqual({ chain: "chain", key: "key" });
});

it("tells who did what, with the names people know", async () => {
  const audit = [
    { at: "2026-12-14T10:00:00Z", by: "Ala", what: "settle-in", on: "open-home", outcome: "done" },
    { at: "2026-12-14T10:01:00Z", by: "Olek", what: "write", on: "lamps/desk", outcome: "refused" },
  ];
  const home = await openHome({ audit, things: [lamp("desk", "Desk lamp")] }, "/settings/activity");
  await home.findByText("Create account");
  await home.findByText("Olek, Desk lamp");
  expect(home.getByText("Refused").className).toContain("text-signal");
});

it("changes the password, the language, the degrees and the look, and signs out", async () => {
  const home = await openHome({ me: { ...ALA, weak: true } }, "/settings/account");
  await home.findByText("Easy to guess");
  await press(home, /^Password/);
  await home.user.type(inDialog(home).getByLabelText("Current password"), "old");
  await home.user.type(inDialog(home).getByLabelText("New password"), PASSWORD);
  await confirm(home, "Change");
  await home.findByText("Password changed");
  expect(home.last("PUT", "password")).toEqual({ current: "old", password: PASSWORD });

  await press(home, "Dark");
  await waitFor(() => expect(home.last("PUT", "look")).toMatchObject({ mode: "dark" }));
  await press(home, "Fjord");
  await waitFor(() => expect(home.last("PUT", "look")).toMatchObject({ mode: "dark", theme: "fjord" }));
  home.refuses("put", "look", 500, "it was not kept");
  await press(home, "Moss");
  await home.findByText("It was not kept");
  expect(home.getByRole("button", { name: "Fjord" }).getAttribute("aria-pressed")).toBe("true");

  await home.user.selectOptions(home.getByLabelText("Temperature"), "°F");
  await waitFor(() => expect(home.last("PUT", "degrees")).toEqual({ degrees: "fahrenheit" }));

  await home.user.selectOptions(home.getByLabelText("Language"), "de");
  await home.user.click(await home.findByRole("button", { name: "Abmelden" }));
  await home.findByRole("button", { name: "Anmelden" });
});

it("turns two-step sign-in on, makes new codes and turns it off", async () => {
  const home = await openHome({}, "/settings/account");
  home.answers("post", "protection/codes", { pass: "p", secret: "GEZDGNBVGY3TQOJQ", address: "otpauth://totp/x" });
  home.answers("put", "protection/codes", ["aaaa-bbbb", "cccc-dddd"]);
  home.answers("post", "protection/recovery", ["eeee-ffff"]);
  const check = async (action: string) => {
    await home.user.type(inDialog(home).getByLabelText("Current password"), PASSWORD);
    await confirm(home, action);
  };
  await home.user.click(await home.findByRole("button", { name: /^Two-step sign-in/ }));
  await check("Continue");
  await home.findByRole("img", { name: "QR code" });
  home.getByText("GEZD GNBV GY3T QOJQ");
  await home.user.type(inDialog(home).getByLabelText("Code from the app"), CODE);
  home.state.protection = { ...home.state.protection, asksForCode: true, codesLeft: 2, otherSessions: 1 };
  await confirm(home, "Turn on");
  await home.findByText("cccc-dddd");
  await confirm(home, "Done");

  await home.user.click(await home.findByRole("button", { name: /^Recovery codes/ }));
  await check("Create");
  await home.findByText("eeee-ffff");
  await confirm(home, "Done");
  await press(home, "Sign out other devices");
  await home.findByText("Other devices signed out");
  await press(home, /^Two-step sign-in/);
  await check("Turn off");
  await waitFor(() => expect(home.last("DELETE", "protection/codes")).toEqual({ password: PASSWORD }));
});

it("adds a passkey of this device and removes it", async () => {
  vi.stubGlobal("isSecureContext", true);
  const home = await openHome({}, "/settings/account");
  home.answers("post", "protection/passkeys", { pass: "p", options: {} });
  passkey.startRegistration.mockResolvedValueOnce({ id: "k" });
  await home.user.click(await home.findByRole("button", { name: "Add passkey" }));
  await home.user.type(inDialog(home).getByLabelText("Current password"), PASSWORD);
  home.state.protection = { ...home.state.protection, passkeys: [{ id: "k", name: "Mac", host: "home.local", added: 1_800_000_000, used: null }] };
  await confirm(home, "Continue");
  await home.findByText("Passkey added");
  await home.user.click(await home.findByRole("button", { name: /^Passkey on Mac/ }));
  await home.user.type(inDialog(home).getByLabelText("Current password"), PASSWORD);
  await confirm(home, "Remove");
  await waitFor(() => expect(home.last("DELETE", "protection/passkeys/k")).toEqual({ password: PASSWORD }));
});

it("keeps settings of the home from somebody who does not run it", async () => {
  const home = await openHome({ me: { ...ALA, admin: false } }, "/settings/people");
  await home.findByRole("button", { name: "Sign out" });
  expect(home.queryByText("Add person")).toBeNull();
  expect(home.queryByRole("link", { name: "People" })).toBeNull();
});
