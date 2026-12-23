import { QueryClientProvider } from "@tanstack/react-query";
import { act, render } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { delay, http, HttpResponse, type HttpHandler } from "msw";
import { setupServer } from "msw/node";
import { toast } from "sonner";
import { afterAll, afterEach, beforeAll, vi } from "vitest";
import { App } from "../App";
import { speak } from "../i18n";
import { change } from "../look";
import { queries } from "../queries";
import { unfollow } from "../things/store";
import { Toasts } from "../Toasts";
import type {
  AppLink,
  AuditEntry,
  BackupFile,
  Board,
  Certificate,
  Device,
  LogEntry,
  Me,
  Offer,
  Person,
  Places,
  Plugin,
  Protection,
  Role,
  Shown,
  Span,
} from "../types";

const WIDTH = 1200;
const CODE = "123456";

/** Everything a portal knows, for a test to start from and to look at. */
export type State = {
  settled: boolean;
  hasPasskeys: boolean;
  me: Me | null;
  password: string;
  asksForCode: boolean;
  things: Shown[];
  apps: AppLink[];
  boards: Board[];
  people: Person[];
  roles: Role[];
  plugins: Plugin[];
  offers: Offer[];
  places: Places;
  audit: AuditEntry[];
  protection: Protection;
  certificate: Certificate;
  backups: BackupFile[];
  lines: LogEntry[];
  spans: Span[];
  devices: Device[];
  devicesRead: "fine" | "slow" | "gone";
  pairing: Pairing;
};

/** A device that waits for its code, and the window of the portal for it. */
export type Pairing = { isOpen: boolean; opened: number; seconds: number; code: string; name: string };

export type Asked = { method: string; path: string; body: unknown };

export const ALA: Me = {
  id: "ala",
  name: "Ala",
  admin: true,
  language: "en",
  look: null,
  degrees: null,
  hidden: ["protection"],
  weak: false,
  guarded: false,
};

/** A lamp that can be switched, dimmed and told to do something. */
export const lamp = (id: string, title: string, more: Partial<Shown["thing"]> = {}): Shown => ({
  plugin: "lamps",
  level: "control",
  thing: {
    id,
    title,
    area: "Kitchen",
    is: ["light"],
    available: true,
    properties: {
      on: { type: "boolean", means: "on-off", writable: true },
      brightness: { type: "number", means: "level", unit: "%", minimum: 1, maximum: 100, writable: true },
      effect: { enum: ["none", "candle"], title: "Effect", writable: true },
      label: { type: "string", title: "Label", writable: true },
      color: { type: "object", means: "color", writable: true, properties: { hue: { type: "number" }, saturation: { type: "number" } } },
    },
    actions: {
      blink: { title: "Blink" },
      start: { title: "Start", means: "start" },
      fade: { title: "Fade", input: { type: "object", properties: { seconds: { type: "number", minimum: 1, maximum: 9 } } } },
    },
    values: { on: false, brightness: 40, effect: "none", label: "Left", color: { hue: 40, saturation: 70 } },
    ...more,
  },
});

export const plugin = (id: string, name: string, more: Partial<Plugin> = {}): Plugin => ({
  manifest: { id, name, version: "0.1.0", description: `${name} at home`, view: false, uses: [] },
  source: null,
  update: null,
  lastBackup: null,
  enabled: true,
  health: { state: "running" },
  database: "open-home",
  backupPlace: "open-home",
  backupEvery: "day",
  backupsKept: 14,
  numbers: { acts: 4, failures: { gone: 1 }, seconds: 0.2, changes: 3, events: 2, starts: 1, processor: 0.01, memory: 3_000_000, own: { robots: 2 } },
  ...more,
});

const empty = (): State => ({
  settled: true,
  hasPasskeys: false,
  me: ALA,
  password: "correct horse battery",
  asksForCode: false,
  things: [],
  apps: [],
  boards: [],
  people: [{ id: "ala", name: "Ala", role: "administrator", guarded: false }],
  roles: [
    { id: "administrator", name: "Administrator", grants: [{ on: "everything", level: "manage" }] },
    { id: "family", name: "Family", grants: [{ on: "everything", level: "control" }] },
  ],
  plugins: [],
  offers: [],
  places: {
    databases: [{ id: "open-home", name: "Open Home", kind: "sqlite" }],
    backupPlaces: [{ id: "open-home", name: "Open Home", kind: "folder" }],
    kindsOfDatabases: ["sqlite", "postgres"],
    kindsOfBackupPlaces: ["folder"],
  },
  audit: [],
  protection: { asksForCode: false, codesLeft: 0, passkeys: [], otherSessions: 0 },
  certificate: { own: false, names: ["home.local"], keys: ["ECDSA"], until: Date.now() / 1000 + 300 * 86_400 },
  backups: [],
  lines: [],
  spans: [],
  devices: [],
  devicesRead: "fine",
  pairing: { isOpen: false, opened: 0, seconds: 300, code: "7K4M2P", name: "Pocket" },
});

const server = setupServer();
const streams = new Set<Stream>();
const done = () => new HttpResponse(null, { status: 204 });
const refuse = (status: number, message: string) => HttpResponse.json({ message }, { status });

/** The stream of changes. A test speaks on it in place of the portal. */
class Stream extends EventTarget {
  static CLOSED = 2;
  readyState = 1;

  constructor(readonly address: string) {
    super();
    streams.add(this);
    queueMicrotask(() => this.dispatchEvent(new Event("open")));
  }

  close() {
    streams.delete(this);
  }
}

beforeAll(() => {
  server.listen({ onUnhandledFrame: "error" });
  Object.defineProperty(HTMLElement.prototype, "clientWidth", { configurable: true, get: () => WIDTH });
  HTMLElement.prototype.setPointerCapture = () => undefined;
});

afterEach(async () => {
  unfollow();
  toast.dismiss();
  queries.clear();
  server.resetHandlers();
  streams.clear();
  localStorage.clear();
  vi.unstubAllGlobals();
  change({ theme: "graphite", mode: "system" });
  await speak("en", false);
});

afterAll(() => server.close());

/** Opens the interface on a portal that lives only in this test. */
export async function openHome(start: Partial<State> = {}, path = "/") {
  const state: State = { ...empty(), ...start };
  const asked: Asked[] = [];
  vi.stubGlobal("EventSource", Stream);
  window.history.replaceState(null, "", path);

  const tell = (name: string, data: unknown) =>
    act(() => streams.forEach((stream) => stream.dispatchEvent(new MessageEvent(name, { data: JSON.stringify(data) }))));
  const reads = <K extends keyof State>(address: string, key: K) =>
    http.get(`*/api/${address}`, () => HttpResponse.json(state[key] as never));
  const pluginOf = (id: unknown) => state.plugins.find(({ manifest }) => manifest.id === id);
  const bodyOf = async <T,>(request: Request) => (await request.clone().json()) as T;
  const enter = () => {
    state.me = ALA;
    return done();
  };

  const handlers: HttpHandler[] = [
    http.get("*/api/state", () =>
      HttpResponse.json({ settled: state.settled, passkeys: state.hasPasskeys, version: state.me && "0.1.5", me: state.me }),
    ),
    http.post("*/api/settle-in", async ({ request }) => {
      const { name } = await bodyOf<{ name: string }>(request);
      state.settled = true;
      state.me = { ...ALA, name };
      return done();
    }),
    http.get("*/api/puzzle", () => HttpResponse.json({ parameters: { expiresAt: Date.now() / 1000 + 600 }, signature: "s" })),
    http.post("*/api/session", async ({ request }) => {
      const { password } = await bodyOf<{ password: string }>(request);
      if (password !== state.password) {
        return refuse(403, "the name or the password is wrong");
      }
      return state.asksForCode ? HttpResponse.json({ pass: "p" }) : enter();
    }),
    http.post("*/api/session/code", async ({ request }) => {
      const { code } = await bodyOf<{ code: string }>(request);
      return code === CODE || code.includes("-") ? enter() : refuse(403, "the code is wrong");
    }),
    http.post("*/api/session/passkey", () => HttpResponse.json({ pass: "p", options: {} })),
    http.put("*/api/session/passkey", enter),
    http.delete("*/api/session", () => {
      state.me = null;
      return done();
    }),
    http.delete("*/api/session/others", () => {
      state.protection = { ...state.protection, otherSessions: 0 };
      return done();
    }),
    http.delete("*/api/notices/:notice", ({ params }) => {
      state.me = state.me && { ...state.me, hidden: [...state.me.hidden, params.notice as "password"] };
      return done();
    }),
    http.put("*/api/look", async ({ request }) => {
      const look = await bodyOf<Me["look"]>(request);
      state.me = state.me && { ...state.me, look };
      return done();
    }),
    http.put("*/api/degrees", async ({ request }) => {
      const { degrees } = await bodyOf<{ degrees: Me["degrees"] }>(request);
      state.me = state.me && { ...state.me, degrees };
      return done();
    }),
    http.put("*/api/language", async ({ request }) => {
      const { language } = await bodyOf<{ language: string }>(request);
      state.me = state.me && { ...state.me, language };
      return done();
    }),
    reads("apps", "apps"),
    reads("people", "people"),
    reads("roles", "roles"),
    http.get("*/api/devices", async () => {
      if (state.devicesRead === "slow") {
        await delay("infinite");
      }
      return state.devicesRead === "gone" ? refuse(500, "the devices cannot be read") : HttpResponse.json(state.devices);
    }),
    reads("plugins", "plugins"),
    reads("catalog", "offers"),
    reads("places", "places"),
    reads("audit", "audit"),
    reads("protection", "protection"),
    reads("certificate", "certificate"),
    reads("boards", "boards"),
    reads("plugins/:id/backups", "backups"),
    reads("plugins/:id/lines", "lines"),
    reads("plugins/:id/spans", "spans"),
    http.get("*/api/plugins/:id", ({ params }) => {
      const found = pluginOf(params.id);
      return found ? HttpResponse.json(found) : refuse(404, "there is no such plugin");
    }),
    http.get("*/api/plugins/:id/picture/*", () => new HttpResponse(null, { status: 404 })),
    http.post("*/api/plugins/:id/view", ({ params }) => HttpResponse.json({ address: `/plugins/${params.id}/secret/` })),
    http.get("*/plugins/:id/secret/*", () => HttpResponse.json({})),
    http.put("*/api/boards/:id", async ({ request }) => {
      const board = await bodyOf<Board>(request);
      state.boards = [...state.boards.filter((one) => one.id !== board.id), board];
      return done();
    }),
    http.delete("*/api/boards/:id", ({ params }) => {
      state.boards = state.boards.filter((one) => one.id !== params.id);
      return done();
    }),
    http.post("*/api/act", async ({ request }) => {
      const act = await bodyOf<{ plugin: string; thing: string; do: { write?: { property: string; value: unknown } } }>(request);
      const shown = state.things.find((one) => one.plugin === act.plugin && one.thing.id === act.thing);
      if (shown && act.do.write) {
        const { property, value } = act.do.write;
        shown.thing = { ...shown.thing, values: { ...shown.thing.values, [property]: value } };
        tell("thing", shown);
      }
      return HttpResponse.json(null);
    }),
    http.post("*/api/people", async ({ request }) => {
      const { name, role } = await bodyOf<Person>(request);
      state.people = [...state.people, { id: name.toLowerCase(), name, role, guarded: false }];
      return done();
    }),
    http.delete("*/api/people/:id", ({ params }) => {
      state.people = state.people.filter((one) => one.id !== params.id);
      return done();
    }),
    http.put("*/api/people/:id/role", async ({ params, request }) => {
      const { role } = await bodyOf<Person>(request);
      state.people = state.people.map((one) => (one.id === params.id ? { ...one, role } : one));
      return done();
    }),
    http.post("*/api/roles", async ({ request }) => {
      const role = await bodyOf<Role>(request);
      state.roles = [...state.roles, { ...role, id: role.name.toLowerCase() }];
      return done();
    }),
    http.delete("*/api/roles/:id", ({ params }) => {
      state.roles = state.roles.filter((one) => one.id !== params.id);
      return done();
    }),
    http.post("*/api/devices/window", () => {
      state.pairing = { ...state.pairing, isOpen: true, opened: state.pairing.opened + 1 };
      return HttpResponse.json({ until: Date.now() / 1000 + state.pairing.seconds });
    }),
    http.delete("*/api/devices/window", () => {
      state.pairing = { ...state.pairing, isOpen: false };
      return done();
    }),
    http.post("*/api/devices", async ({ request }) => {
      const { code, level, password } = await bodyOf<{ code: string; level: Device["level"]; password: string }>(request);
      if (!state.pairing.isOpen) {
        return refuse(403, "nobody is adding a device");
      }
      if (password !== state.password) {
        return refuse(422, "wrong current password");
      }
      if (code.replace(/[^0-9a-z]/gi, "").toUpperCase() !== state.pairing.code) {
        return refuse(403, "this code is not right");
      }
      const device = { id: `device-${state.devices.length + 1}`, name: state.pairing.name, level, added: Date.now() / 1000, used: Date.now() / 1000 };
      state.devices = [...state.devices, device];
      state.pairing = { ...state.pairing, isOpen: false };
      return HttpResponse.json(device);
    }),
    http.delete("*/api/devices/:id", ({ params }) => {
      state.devices = state.devices.filter((one) => one.id !== params.id);
      return done();
    }),
    http.post("*/api/plugins/:id/update", () => HttpResponse.json(null)),
    http.put("*/api/plugins/:id/switch", async ({ params, request }) => {
      const { enabled } = await bodyOf<{ enabled: boolean }>(request);
      state.plugins = state.plugins.map((one) =>
        one.manifest.id === params.id ? { ...one, enabled, health: { state: enabled ? "running" : "stopped" } } : one,
      );
      return done();
    }),
    http.delete("*/api/plugins/:id", ({ params }) => {
      state.plugins = state.plugins.filter(({ manifest }) => manifest.id !== params.id);
      return done();
    }),
    http.all("*/api/*", ({ request }) => (request.method === "GET" ? refuse(404, "nothing here") : done())),
  ];
  server.use(...handlers);

  const listener = async ({ request }: { request: Request }) => {
    if (request.method !== "GET") {
      const text = await request.clone().text();
      const isJson = request.headers.get("content-type") === "application/json" && text !== "";
      asked.push({ method: request.method, path: new URL(request.url).pathname.replace("/api/", ""), body: isJson ? JSON.parse(text) : text });
    }
  };
  server.events.removeAllListeners();
  server.events.on("request:start", listener);

  const user = userEvent.setup();
  const screen = render(
    <QueryClientProvider client={queries}>
      <App />
      <Toasts />
    </QueryClientProvider>,
  );
  const follows = async () => {
    await vi.waitFor(() => {
      if (streams.size === 0) {
        throw new Error("nobody follows the changes");
      }
    });
    tell("things", state.things);
  };
  if (state.me) {
    await follows();
  }

  return {
    ...screen,
    user,
    state,
    asked,
    tell,
    follows,
    /** What was asked last in this way. */
    last: (method: string, path: string) => asked.findLast((one) => one.method === method && one.path === path)?.body,
    /** From now on the portal refuses this. */
    refuses: (method: "get" | "post" | "put" | "delete", path: string, status: number, message: string) =>
      server.use(http[method](`*/api/${path}`, () => refuse(status, message))),
    answers: (method: "get" | "post" | "put" | "delete", path: string, body: unknown) =>
      server.use(http[method](`*/api/${path}`, () => HttpResponse.json(body as never))),
    /** The portal is gone, and with `isOver` so is the session. */
    lose: (isOver: boolean) =>
      act(() =>
        streams.forEach((stream) => {
          stream.readyState = isOver ? Stream.CLOSED : 0;
          stream.dispatchEvent(new Event("error"));
        }),
      ),
  };
}

export type Opened = Awaited<ReturnType<typeof openHome>>;
export { CODE };
