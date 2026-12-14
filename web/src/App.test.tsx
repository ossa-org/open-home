import { fireEvent, waitFor } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { ALA, CODE, lamp, openHome } from "./testing/portal";

vi.mock("altcha/lib", () => ({ solveChallengeWorkers: async () => ({ counter: 1 }) }));
const passkey = vi.hoisted(() => ({ startAuthentication: vi.fn(), startRegistration: vi.fn() }));
vi.mock("@simplewebauthn/browser", () => ({ browserSupportsWebAuthn: () => true, ...passkey }));

const PASSWORD = "correct horse battery";

it("makes the first account and goes in", async () => {
  const home = await openHome({ settled: false, me: null });
  await home.user.type(await home.findByLabelText("Name"), "Ala");
  await home.user.type(home.getByLabelText("Password"), PASSWORD);
  await home.user.click(home.getByRole("button", { name: "Create account" }));
  await home.findByRole("heading", { name: "Home" });
  expect(home.last("POST", "settle-in")).toEqual({ name: "Ala", password: PASSWORD, language: "en" });
});

it("speaks the language that is chosen at the door", async () => {
  const home = await openHome({ settled: false, me: null });
  await home.user.selectOptions(await home.findByLabelText("Language"), "pl");
  await home.findByRole("button", { name: "Utwórz konto" });
});

it("says a wrong password, and lets in with the right one", async () => {
  const home = await openHome({ me: null });
  await home.user.type(await home.findByLabelText("Name"), "Ala");
  await home.user.type(home.getByLabelText("Password"), "wrong");
  await home.user.click(home.getByRole("switch"));
  await home.findByText("Verified");
  await home.user.click(home.getByRole("button", { name: "Sign in" }));
  await home.findByText(/name or.*password/i);
  await home.user.clear(home.getByLabelText("Password"));
  await home.user.type(home.getByLabelText("Password"), PASSWORD);
  await home.user.click(home.getByRole("button", { name: "Sign in" }));
  await home.findByRole("heading", { name: "Home" });
  expect(home.last("POST", "session")).toMatchObject({ puzzle: { solution: { counter: 1 } } });
});

it("asks for a code, takes a recovery code instead, and goes back", async () => {
  const home = await openHome({ me: null, asksForCode: true });
  const signIn = async () => {
    await home.user.type(await home.findByLabelText("Name"), "Ala");
    await home.user.type(home.getByLabelText("Password"), PASSWORD);
    await home.user.click(home.getByRole("switch"));
    await home.user.click(home.getByRole("button", { name: "Sign in" }));
  };
  await signIn();
  await home.user.type(await home.findByLabelText("Code from the app"), "000000");
  await home.user.click(home.getByRole("button", { name: "Sign in" }));
  await home.findByText(/code.*wrong/i);
  await home.user.click(home.getByRole("button", { name: "Back" }));
  await signIn();
  await home.user.click(await home.findByRole("button", { name: "Use a recovery code" }));
  await home.user.click(home.getByRole("button", { name: "Use the app" }));
  await home.user.type(home.getByLabelText("Code from the app"), CODE);
  await home.user.click(home.getByRole("button", { name: "Sign in" }));
  await home.findByRole("heading", { name: "Home" });
});

it("goes in with a passkey, and stays quiet when the person changes their mind", async () => {
  vi.stubGlobal("isSecureContext", true);
  const home = await openHome({ me: null, hasPasskeys: true });
  passkey.startAuthentication.mockRejectedValueOnce(Object.assign(new Error("closed"), { name: "NotAllowedError" }));
  const open = await home.findByRole("button", { name: "Use a passkey" });
  await home.user.click(open);
  await waitFor(() => expect(open).toHaveProperty("disabled", false));
  expect(home.getByRole("alert").textContent).toBe("");

  passkey.startAuthentication.mockRejectedValueOnce(new Error("An SSL certificate error occurred"));
  await home.user.click(open);
  await home.findByText("Passkeys need a certificate that the browser trusts");

  passkey.startAuthentication.mockResolvedValueOnce({ id: "k" });
  await home.user.click(open);
  await home.findByRole("heading", { name: "Home" });
  expect(home.last("PUT", "session/passkey")).toEqual({ pass: "p", answer: { id: "k" } });
});

it("goes back to the door when the session is over", async () => {
  const home = await openHome({ things: [lamp("desk", "Desk lamp")] });
  await home.findByRole("switch", { name: "Desk lamp" });
  home.state.me = null;
  home.lose(true);
  await home.findByRole("button", { name: "Sign in" });
  expect(home.queryByText("Desk lamp")).toBeNull();
});

it("says that the portal is away, and is quiet when it is back", async () => {
  const home = await openHome();
  await home.findByRole("heading", { name: "Home" });
  home.lose(false);
  await home.findByText("Reconnecting");
  home.tell("things", []);
  await waitFor(() => expect(home.queryByText("Reconnecting")).toBeNull());
});

it("says nothing is shared with somebody who may see nothing", async () => {
  const home = await openHome({ me: { ...ALA, admin: false } });
  await home.findByText("Nothing shared with you yet");
  expect(home.queryByText("Add first plugin")).toBeNull();
});

it("opens the page of a plugin in a frame without rights to the portal", async () => {
  const robot = lamp("dusty", "Robot", { view: "/robots/dusty" });
  const home = await openHome(
    { things: [robot], apps: [{ id: "lamps", name: "Lamps", view: true }] },
    "/open/lamps/dusty",
  );
  const frame = await home.findByTitle("Lamps");
  expect(frame.getAttribute("src")).toBe("/plugins/lamps/secret/robots/dusty");
  expect(frame.getAttribute("sandbox")).not.toContain("allow-same-origin");
  expect(home.getByRole("link", { name: "Robot" }).getAttribute("aria-current")).toBe("page");
});

it("folds the sidebar, keeps it so, and names a link beside its icon", async () => {
  const home = await openHome();
  await home.user.click(await home.findByRole("button", { name: "Toggle sidebar" }));
  expect(localStorage.getItem("sidebar")).toBe("collapsed");
  await home.user.hover(home.getByRole("link", { name: "Settings" }));
  expect(home.getByRole("tooltip").textContent).toBe("Settings");
  await home.user.unhover(home.getByRole("link", { name: "Settings" }));
  expect(home.queryByRole("tooltip")).toBeNull();
  fireEvent.keyDown(window, { key: "b", ctrlKey: true });
  expect(localStorage.getItem("sidebar")).toBe("expanded");
});

it("makes a dashboard and says why it could not", async () => {
  const home = await openHome();
  home.refuses("put", "boards/:id", 507, "the disk is full");
  await home.user.click(await home.findByRole("button", { name: "New dashboard" }));
  await home.user.type(home.getByLabelText("Name"), "Evening");
  await home.user.click(home.getByRole("button", { name: "Create" }));
  await home.findByText("The disk is full");
});

it("opens the sidebar over the page on a phone, and closes it with a choice", async () => {
  (window as unknown as { happyDOM: { setViewport: (size: object) => void } }).happyDOM.setViewport({ width: 390, height: 800 });
  const home = await openHome();
  await home.user.click(await home.findByRole("button", { name: "Toggle sidebar" }));
  expect(home.getByRole("dialog", { name: "Sidebar" })).toBeDefined();
  await home.user.click(home.getByRole("link", { name: "Settings" }));
  expect(home.queryByRole("dialog", { name: "Sidebar" })).toBeNull();
  expect(window.location.pathname).toBe("/settings");
  (window as unknown as { happyDOM: { setViewport: (size: object) => void } }).happyDOM.setViewport({ width: 1280, height: 800 });
});
