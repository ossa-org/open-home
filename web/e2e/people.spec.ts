import { expect, installLamps, settleIn, signIn, test } from "./home";

const GUEST = { name: "Olek", password: "seven green bicycles" };

test("a person sees and does only what the role allows", async ({ page, home, browser }) => {
  await settleIn(page, home);
  await installLamps(page, home);

  await test.step("the administrator makes a role for one room and a person with it", async () => {
    await page.goto(`${home.address}/settings/people`);
    await page.getByRole("button", { name: "Add role" }).click();
    await page.getByRole("dialog").getByLabel("Name").fill("Guest");
    await page.getByLabel("What").selectOption({ label: "Kitchen" });
    await page.getByRole("button", { name: "Save" }).click();
    await page.getByRole("button", { name: "Add person" }).click();
    await page.getByRole("dialog").getByLabel("Name").fill(GUEST.name);
    await page.getByLabel("Password", { exact: true }).fill(GUEST.password);
    await page.getByLabel("Role").selectOption({ label: "Guest" });
    await page.getByRole("button", { name: "Add", exact: true }).click();
    await expect(page.getByRole("button", { name: GUEST.name })).toContainText("Guest");
  });

  const context = await browser.newContext({ ignoreHTTPSErrors: true, locale: "en-GB" });
  const guest = await context.newPage();

  await test.step("a wrong password lets nobody in", async () => {
    await guest.goto(home.address);
    await signIn(guest, GUEST.name, "seven green bicycle");
    await expect(guest.getByRole("alert")).not.toBeEmpty();
  });

  await test.step("the guest sees the lamp of the kitchen and cannot switch it", async () => {
    await guest.getByLabel("Password", { exact: true }).fill(GUEST.password);
    await guest.getByRole("button", { name: "Sign in", exact: true }).click();
    await expect(guest.getByRole("button", { name: "Ceiling" }).first()).toBeVisible();
    await expect(guest.getByText("Desk lamp")).toHaveCount(0);
    await expect(guest.getByRole("switch", { name: "Ceiling" })).toHaveCount(0);
  });

  await test.step("the portal refuses what the screen does not offer", async () => {
    const headers = { origin: home.address };
    const write = (thing: string) =>
      guest.request.post(`${home.address}/api/act`, {
        headers,
        data: { plugin: "lamps", thing, do: { write: { property: "on", value: true } } },
      });
    expect([403, 404]).toContain((await write("ceiling")).status());
    expect([403, 404]).toContain((await write("desk")).status());
    for (const path of ["people", "roles", "plugins", "audit", "places", "archive"]) {
      expect((await guest.request.get(`${home.address}/api/${path}`)).status(), path).toBe(403);
    }
    await guest.goto(`${home.address}/settings/people`);
    await expect(guest.getByText("Sign out", { exact: true })).toBeVisible();
    await expect(guest.getByText("Add person")).toHaveCount(0);
  });

  await test.step("a removed person is out at once", async () => {
    await page.getByRole("button", { name: GUEST.name }).click();
    await page.getByRole("button", { name: "Remove" }).click();
    await page.getByRole("button", { name: "Remove" }).click();
    await expect(page.getByRole("button", { name: GUEST.name })).toHaveCount(0);
    await guest.goto(home.address);
    await expect(guest.getByRole("button", { name: "Sign in", exact: true })).toBeVisible();
  });
  await context.close();
});
