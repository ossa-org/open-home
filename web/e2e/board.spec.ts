import type { Page } from "@playwright/test";
import { expect, installLamps, settleIn, test } from "./home";

const GAP = 12;
const STILL_MS = 300;

const lamp = (page: Page) => page.getByRole("switch", { name: "Desk lamp" });

/** The edges of every widget, to the nearest pixel. */
const edges = (page: Page) =>
  page.locator(".board > .widget").evaluateAll((all) =>
    all.map((one) => {
      const { left, right, top, bottom } = one.getBoundingClientRect();
      return { left: Math.round(left), right: Math.round(right), top: Math.round(top), bottom: Math.round(bottom) };
    }),
  );

/** The edges once nothing moved for a while. */
async function restingEdges(page: Page) {
  await page.waitForFunction((still) => {
    const kept = window as { moved?: { edges: string; at: number } };
    const now = [...document.querySelectorAll(".board > .widget")].map((one) => JSON.stringify(one.getBoundingClientRect())).join();
    if (kept.moved?.edges !== now) {
      kept.moved = { edges: now, at: performance.now() };
    }
    return performance.now() - kept.moved.at > still;
  }, STILL_MS);
  return edges(page);
}

const overflow = (page: Page) =>
  page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);

/** The smallest distance between neighbours in a row. */
function gapsOf(all: Awaited<ReturnType<typeof edges>>): number[] {
  return all.flatMap((one) => {
    const beside = all.filter((other) => other.left >= one.right && other.top < one.bottom && other.bottom > one.top);
    return beside.length ? [Math.min(...beside.map((other) => other.left - one.right))] : [];
  });
}

test("a home from the first account to a dashboard that is used", async ({ page, home }) => {
  await test.step("the first person makes an account and installs a plugin", async () => {
    await settleIn(page, home);
    await expect(page.getByRole("link", { name: "Add first plugin" })).toBeVisible();
    await installLamps(page, home);
  });

  await test.step("the lamps are on the dashboard and light up", async () => {
    await page.getByRole("link", { name: "Open Home" }).click();
    await expect(lamp(page)).toHaveAttribute("aria-checked", "false");
    await lamp(page).click();
    await expect(lamp(page)).toHaveAttribute("aria-checked", "true");
  });

  await test.step("a second screen follows at once", async () => {
    const other = await page.context().newPage();
    await other.goto(home.address);
    await expect(lamp(other)).toHaveAttribute("aria-checked", "true");
    await lamp(other).click();
    await expect(lamp(page)).toHaveAttribute("aria-checked", "false");
    await other.close();
  });

  await test.step("a new dashboard gets widgets", async () => {
    await page.getByRole("button", { name: "New dashboard" }).click();
    await page.getByRole("dialog").getByLabel("Name").fill("Evening");
    await page.getByRole("button", { name: "Create" }).click();
    for (const offer of ["Component", "Value", "Button"]) {
      await page.getByRole("button", { name: "Add widget", exact: true }).first().click();
      await page.locator(".offers").getByText(offer, { exact: true }).click();
      await page.getByRole("button", { name: "Add", exact: true }).click();
      await expect(page.getByRole("dialog")).toHaveCount(0);
    }
    await expect(page.locator(".board > .widget")).toHaveCount(3);
  });

  await test.step("a widget goes where the hand puts it and stays there", async () => {
    const card = page.locator('.board > .widget[data-kind="card"]');
    const from = (await card.boundingBox())!;
    const hand = { x: from.x + from.width / 2, y: from.y + from.height / 2 };
    await page.mouse.move(hand.x, hand.y);
    await page.mouse.down();
    await page.mouse.move(hand.x + 260, hand.y, { steps: 12 });
    await page.mouse.move(hand.x + 520, hand.y, { steps: 12 });
    const saved = page.waitForResponse((answer) => answer.url().includes("/api/boards/") && answer.request().method() === "PUT");
    await page.mouse.up();
    expect((await saved).ok()).toBe(true);
    await expect.poll(async () => (await card.boundingBox())!.x).toBeGreaterThan(from.x + 300);
    await page.getByRole("button", { name: "Done" }).click();
    const before = await restingEdges(page);
    await page.reload();
    await expect(page.locator(".board > .widget")).toHaveCount(3);
    expect(await restingEdges(page)).toEqual(before);
  });

  await test.step("the gaps are the same and nothing sticks out or overlaps, on a desk and on a phone", async () => {
    for (const width of [1600, 1280, 900, 600, 390, 320]) {
      await page.setViewportSize({ width, height: 800 });
      await expect.poll(() => overflow(page), { message: `at ${width}` }).toBe(0);
      const all = await restingEdges(page);
      const touching = all.filter((one, at) =>
        all.slice(at + 1).some((other) => other.left < one.right && other.right > one.left && other.top < one.bottom && other.bottom > one.top),
      );
      expect(touching, `at ${width}`).toEqual([]);
      for (const gap of gapsOf(all)) {
        expect(gap, `at ${width}`).toBeGreaterThanOrEqual(GAP - 1);
      }
    }
  });

  await test.step("everything is there after a restart", async () => {
    await page.setViewportSize({ width: 1280, height: 800 });
    const card = page.locator('.widget[data-kind="card"]').getByRole("switch");
    await card.click();
    await expect(card).toHaveAttribute("aria-checked", "true");
    await home.restart();
    await page.reload();
    await expect(page.getByRole("heading", { name: "Evening" })).toBeVisible();
    await expect(card).toHaveAttribute("aria-checked", "true");
  });
});
