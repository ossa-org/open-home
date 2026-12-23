import { Pocket } from "./pocket";
import { ADMIN, expect, installLamps, settleIn, test } from "./home";

test("a device pairs with a code that a person types, acts as far as it was allowed, and is out when removed", async ({ page, home, request }) => {
  await settleIn(page, home);
  await installLamps(page, home);
  const pocket = new Pocket(home.address, request);

  await test.step("a device that asks while nobody adds one is refused", async () => {
    const answer = await request.post(`${home.address}/api/device/pair`, { data: { commitment: "00".repeat(32) } });
    expect(answer.status()).toBe(403);
  });

  await test.step("the person opens adding, the device shows its code, and the person types it", async () => {
    await page.goto(`${home.address}/settings/account`);
    await page.getByRole("button", { name: "Add device" }).click();
    const dialog = page.getByRole("dialog");
    await expect(dialog.getByPlaceholder("Code on the device screen")).toBeFocused();
    await expect.poll(async () => (await pocket.pair().then(() => true, () => false))).toBe(true);
    await dialog.getByLabel("Code").fill("AAA AAA");
    await dialog.getByLabel("Current password").fill(ADMIN.password);
    await dialog.getByRole("button", { name: "Add", exact: true }).click();
    await expect(dialog.getByRole("alert")).toHaveText("This code is not right");
    await dialog.getByLabel("Code").fill(pocket.code.toLowerCase());
    await dialog.getByRole("button", { name: "Use", exact: true }).click();
    await dialog.getByRole("button", { name: "Add", exact: true }).click();
    await expect(page.getByText("Pocket added")).toBeVisible();
    await expect(page.getByRole("button", { name: /^Pocket/ })).toContainText("Use");
  });

  await test.step("the device signs in and uses a thing", async () => {
    expect(await pocket.signIn()).toBe(200);
    const things = await pocket.things();
    expect(things.status()).toBe(200);
    expect((await pocket.switchOn("ceiling")).status()).toBe(200);
  });

  await test.step("after the removal it is refused", async () => {
    await page.getByRole("button", { name: /^Pocket/ }).click();
    await page.getByRole("dialog").getByRole("button", { name: "Remove" }).click();
    await expect(page.getByRole("button", { name: /^Pocket/ })).toHaveCount(0);
    expect((await pocket.switchOn("ceiling")).status()).toBe(401);
    expect(await pocket.signIn()).toBe(403);
  });
});

test("a name of forty letters never makes a dialog wider than a phone, and the button to remove is whole", async ({ page, home, request }) => {
  await settleIn(page, home);
  const name = "Abcdefghijklmnopqrstuvwxyzabcdefghijklmn";
  const pocket = new Pocket(home.address, request, name);
  await page.setViewportSize({ width: 375, height: 812 });
  await page.goto(`${home.address}/settings/account`);
  await page.getByRole("button", { name: "Add device" }).click();
  await expect.poll(async () => pocket.pair().then(() => true, () => false)).toBe(true);
  const dialog = page.getByRole("dialog");
  await dialog.getByLabel("Code").fill(pocket.code);
  await dialog.getByLabel("Current password").fill(ADMIN.password);
  await dialog.getByRole("button", { name: "Add", exact: true }).click();
  await expect(page.getByText(`${name} added`)).toBeVisible();

  await page.getByRole("button", { name: new RegExp(`^${name.slice(0, 10)}`) }).click();
  const remove = dialog.getByRole("button", { name: "Remove" });
  await expect(remove).toBeVisible();
  const box = await remove.boundingBox();
  expect(box!.x).toBeGreaterThanOrEqual(0);
  expect(box!.x + box!.width).toBeLessThanOrEqual(375);
  const sheet = await dialog.boundingBox();
  expect(sheet!.width).toBeLessThanOrEqual(375 - 24);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(375);
});
