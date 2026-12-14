import { createHmac } from "node:crypto";
import type { Page } from "@playwright/test";
import { ADMIN, expect, settleIn, signIn, test, type Home } from "./home";

const LETTERS = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
const STEP_SECONDS = 30;

/** The six digits that an authenticator app shows for a secret. */
function codeOf(secret: string, step: number): string {
  const bits = [...secret].map((letter) => LETTERS.indexOf(letter).toString(2).padStart(5, "0")).join("");
  const key = Buffer.from((bits.match(/.{8}/g) ?? []).map((byte) => parseInt(byte, 2)));
  const moment = Buffer.alloc(8);
  moment.writeBigUInt64BE(BigInt(step));
  const hash = createHmac("sha1", key).update(moment).digest();
  const digits = hash.readUInt32BE(hash[19] & 15) & 0x7fffffff;
  return String(digits % 1_000_000).padStart(6, "0");
}

const stepNow = () => Math.floor(Date.now() / 1000 / STEP_SECONDS);

async function openAccount(page: Page, home: Home): Promise<void> {
  await page.goto(`${home.address}/settings/account`);
}

async function signOut(page: Page): Promise<void> {
  await page.getByRole("button", { name: "Sign out", exact: true }).click();
  await expect(page.getByRole("button", { name: "Sign in", exact: true })).toBeVisible();
}

test("a passkey opens the door without a password", async ({ page, home }) => {
  await page.context().credentials.install();
  await settleIn(page, home);
  await openAccount(page, home);
  await page.getByRole("button", { name: "Add passkey" }).click();
  await page.getByLabel("Current password").fill(ADMIN.password);
  await page.getByRole("button", { name: "Continue" }).click();
  await expect(page.getByText("Passkey added")).toBeVisible();

  await signOut(page);
  await page.getByRole("button", { name: "Use a passkey" }).click();
  await expect(page.getByRole("heading", { name: "Home", exact: true })).toBeVisible();

  await openAccount(page, home);
  await page.getByRole("button", { name: /^Passkey on/ }).click();
  await page.getByLabel("Current password").fill(ADMIN.password);
  await page.getByRole("button", { name: "Remove" }).click();
  await expect(page.getByRole("button", { name: /^Passkey on/ })).toHaveCount(0);
  await signOut(page);
  await expect(page.getByRole("button", { name: "Use a passkey" })).toHaveCount(0);
});

test("the second step asks for a code, and a recovery code works once", async ({ page, home }) => {
  await settleIn(page, home);
  await openAccount(page, home);
  await page.getByRole("button", { name: "Two-step sign-in" }).click();
  await page.getByLabel("Current password").fill(ADMIN.password);
  await page.getByRole("button", { name: "Continue" }).click();
  const secret = (await page.getByRole("dialog").locator("code").innerText()).replaceAll(" ", "");
  await page.getByLabel("Code from the app").fill(codeOf(secret, stepNow() - 1));
  await page.getByRole("button", { name: "Turn on" }).click();
  const recovery = await page.getByRole("dialog").locator("li code").first().innerText();
  await page.getByRole("button", { name: "Done" }).click();
  await signOut(page);

  await test.step("a wrong code stays outside, the right one goes in", async () => {
    await signIn(page, ADMIN.name, ADMIN.password);
    await page.getByLabel("Code from the app").fill("000000");
    await page.getByRole("button", { name: "Sign in", exact: true }).click();
    await expect(page.getByRole("alert")).not.toBeEmpty();
    await page.getByLabel("Code from the app").fill(codeOf(secret, stepNow()));
    await page.getByRole("button", { name: "Sign in", exact: true }).click();
    await expect(page.getByRole("heading", { name: "Home", exact: true })).toBeVisible();
  });

  const recover = async () => {
    await openAccount(page, home);
    await signOut(page);
    await signIn(page, ADMIN.name, ADMIN.password);
    await page.getByRole("button", { name: "Use a recovery code" }).click();
    await page.getByLabel("Recovery code").fill(recovery);
    await page.getByRole("button", { name: "Sign in", exact: true }).click();
  };
  await recover();
  await expect(page.getByRole("heading", { name: "Home", exact: true })).toBeVisible();
  await recover();
  await expect(page.getByRole("alert")).not.toBeEmpty();
});
