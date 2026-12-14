import { ADMIN, expect, installLamps, settleIn, signIn, test } from "./home";

const MOST_PORTAL_MIB = 24;
const MOST_PLUGIN_MIB = 4;

test("a backup brings back what was lost", async ({ page, home }) => {
  await settleIn(page, home);
  await installLamps(page, home);
  const write = (value: boolean) =>
    page.evaluate(
      (on) =>
        fetch("/api/act", {
          method: "POST",
          headers: { "content-type": "application/json" },
          body: JSON.stringify({ plugin: "lamps", thing: "desk", do: { write: { property: "on", value: on } } }),
        }).then((answer) => answer.status),
      value,
    );
  expect(await write(true)).toBe(200);
  await page.getByRole("button", { name: "Back up now" }).click();
  await expect(page.getByText("Backed up")).toBeVisible();
  expect(await write(false)).toBe(200);

  await page.locator(".line-open", { hasText: /\d B|KB/ }).first().click();
  await page.getByRole("button", { name: "Restore" }).click();
  await expect(page.getByText("Restored")).toBeVisible();
  await page.goto(home.address);
  await expect(page.getByRole("switch", { name: "Desk lamp" })).toHaveAttribute("aria-checked", "true");

  await test.step("a plugin that is off says so, and removing it takes its lamps", async () => {
    await page.goto(`${home.address}/settings/plugins/lamps`);
    await page.getByRole("switch", { name: "Lamps is on" }).click();
    await expect(page.locator(".status", { hasText: "Off" })).toBeVisible();
    await page.getByRole("button", { name: "Remove Lamps" }).click();
    await page.getByRole("button", { name: "Remove", exact: true }).click();
    await expect(page.getByText("All plugins are installed").or(page.getByText("Catalog")).first()).toBeVisible();
    await page.goto(home.address);
    await expect(page.getByRole("link", { name: "Add first plugin" })).toBeVisible();
  });
});

test("the language and the colours go with the person", async ({ page, home }) => {
  await settleIn(page, home);
  await page.goto(`${home.address}/settings/account`);
  await page.getByLabel("Language").selectOption("pl");
  await expect(page.getByRole("heading", { name: "Ustawienia" })).toBeVisible();
  const paper = () => page.evaluate(() => getComputedStyle(document.documentElement).backgroundColor);
  const light = await paper();
  await page.getByRole("group").first().getByRole("button").nth(2).click();
  await expect.poll(paper).not.toBe(light);
  const dark = await paper();
  await page.reload();
  await expect(page.getByRole("heading", { name: "Ustawienia" })).toBeVisible();
  expect(await paper()).toBe(dark);
});

test("a home that rests holds little memory", async ({ page, home }) => {
  await settleIn(page, home);
  await installLamps(page, home);
  for (let time = 0; time < 3; time += 1) {
    await page.goto(`${home.address}/settings/account`);
    await page.getByRole("button", { name: "Sign out", exact: true }).click();
    await signIn(page, ADMIN.name, ADMIN.password);
    await expect(page.getByRole("heading", { name: "Home", exact: true })).toBeVisible();
  }
  const portal = () => home.memoryOf("open-home-server");
  const plugin = () => home.memoryOf("bin/lamps");
  if (process.platform === "linux") {
    await expect.poll(portal, { timeout: 20_000 }).toBeLessThan(MOST_PORTAL_MIB);
    await expect.poll(plugin, { timeout: 20_000 }).toBeLessThan(MOST_PLUGIN_MIB);
  }
  console.log(`the portal holds ${portal().toFixed(1)} MiB, a plugin ${plugin().toFixed(1)} MiB`);
});
