import { execFileSync, spawn, type ChildProcess } from "node:child_process";
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { test as base, type Page } from "@playwright/test";

const ROOT = resolve(import.meta.dirname, "../..");
const PROGRAM = process.env.OPEN_HOME_PROGRAM ?? join(process.env.CARGO_TARGET_DIR ?? join(ROOT, "target"), "release/open-home-server");
const LAMPS = process.env.LAMPS_PROGRAM ?? join(ROOT, "../open-home-sdk/target/release/examples/lamp");
const PORT = 8098;
const PATIENCE_MS = 30_000;

export const ADMIN = { name: "Ala", password: "correct horse battery" };

/** A portal that runs, with everything it said. */
type Program = { process: ChildProcess; log: () => string; end: () => Promise<void> };

/** An empty home of its own for one test. */
export type Home = {
  address: string;
  lamps: string;
  log: () => string;
  restart: () => Promise<void>;
  memoryOf: (program: string) => number;
};

function launch(room: string): Program {
  const portal = spawn(PROGRAM, [], {
    cwd: room,
    env: {
      PATH: process.env.PATH ?? "",
      MALLOC_ARENA_MAX: "2",
      MALLOC_TRIM_THRESHOLD_: "131072",
      OPEN_HOME_ADDRESS: `127.0.0.1:${PORT}`,
      OPEN_HOME_DATA: join(room, "data"),
      OPEN_HOME_WEB: join(ROOT, "web/dist"),
    },
  });
  let said = "";
  const listen = (bytes: Buffer) => {
    said += bytes.toString();
  };
  portal.stdout.on("data", listen);
  portal.stderr.on("data", listen);
  const over = new Promise<void>((done) => {
    portal.on("exit", () => done());
    portal.on("error", (error) => {
      said += error.message;
      done();
    });
  });
  return {
    process: portal,
    log: () => said,
    end: () => {
      portal.kill("SIGTERM");
      return over;
    },
  };
}

async function isReady(portal: Program): Promise<void> {
  const until = Date.now() + PATIENCE_MS;
  while (!(await fetch(`http://127.0.0.1:${PORT}/health`).catch(() => null))?.ok) {
    if (Date.now() > until || portal.process.exitCode !== null) {
      throw new Error(`the portal did not start:\n${portal.log()}`);
    }
    await new Promise((next) => setTimeout(next, 50));
  }
}

/** Packs the lamps of the SDK as a plugin. */
function pack(room: string): string {
  const folder = join(room, "lamps");
  mkdirSync(join(folder, "bin"), { recursive: true });
  cpSync(LAMPS, join(folder, "bin/lamps"));
  const manifest = { protocol: 1, id: "lamps", name: "Lamps", version: "0.1.0", description: "Two lamps", run: "bin/lamps" };
  writeFileSync(join(folder, "open-home.json"), JSON.stringify(manifest));
  const file = join(room, "lamps.tar.gz");
  execFileSync("tar", ["-czf", file, "-C", folder, "."]);
  return file;
}

/** The memory of a program that only it holds, in MiB. Only Linux tells it apart from shared memory. */
function memoryOf(program: string): number {
  const all = execFileSync("ps", ["-axo", "pid=,rss=,command="], { encoding: "utf8" }).split("\n");
  const [id, resident] = all.map((one) => one.trim().split(/\s+/)).find(([, , command]) => command?.endsWith(program)) ?? [];
  if (!id) {
    throw new Error(`${program} does not run`);
  }
  const status = process.platform === "linux" ? readFileSync(`/proc/${id}/status`, "utf8") : "";
  return Number(/^RssAnon:\s+(\d+)/m.exec(status)?.[1] ?? resident) / 1024;
}

export const test = base.extend<{ home: Home }>({
  home: async ({ page }, use, about) => {
    const room = mkdtempSync("/tmp/open-home-");
    const errors: string[] = [];
    page.on("pageerror", (error) => errors.push(error.message));
    let portal = launch(room);
    let before = "";
    const log = () => before + portal.log();
    try {
      await isReady(portal);
      await use({
        address: `https://localhost:${PORT}`,
        lamps: pack(room),
        log,
        restart: async () => {
          await portal.end();
          before += portal.log();
          portal = launch(room);
          await isReady(portal);
        },
        memoryOf,
      });
      base.expect(errors).toEqual([]);
      base.expect(log()).not.toContain(ADMIN.password);
    } finally {
      await portal.end();
      if (about.status !== about.expectedStatus) {
        await about.attach("portal.log", { body: log() });
      }
      rmSync(room, { recursive: true });
    }
  },
});

/** Makes the first account, the way the first person does. */
export async function settleIn(page: Page, home: Home): Promise<void> {
  await page.goto(home.address);
  await page.getByLabel("Name").fill(ADMIN.name);
  await page.getByLabel("Password", { exact: true }).fill(ADMIN.password);
  await page.getByRole("button", { name: "Create account" }).click();
  await base.expect(page.getByRole("heading", { name: "Home", exact: true })).toBeVisible();
}

export async function signIn(page: Page, name: string, password: string): Promise<void> {
  await page.getByLabel("Name").fill(name);
  await page.getByLabel("Password", { exact: true }).fill(password);
  await page.getByRole("switch").click();
  await page.getByRole("button", { name: "Sign in", exact: true }).click();
}

export async function installLamps(page: Page, home: Home): Promise<void> {
  await page.goto(`${home.address}/settings/plugins`);
  await page.locator("input[type=file]").first().setInputFiles(home.lamps);
  await page.getByRole("button", { name: "Install", exact: true }).click();
  await base.expect(page.getByText("Running")).toBeVisible();
}

export { expect } from "@playwright/test";
