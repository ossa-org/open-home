import type { Degrees } from "./degrees";
import type { Look } from "./look";
import type { ActionMeaning, Kind, Meaning } from "./things/words";

export type Level = "view" | "control" | "manage";

/** The part of JSON Schema that plugins describe values with. */
export type Schema = {
  type?: string;
  enum?: unknown[];
  oneOf?: { const?: unknown; title?: string }[];
  default?: unknown;
  minimum?: number;
  maximum?: number;
  multipleOf?: number;
  maxLength?: number;
  properties?: Record<string, Schema>;
  required?: string[];
  title?: string;
};

export type Property = Schema & {
  means?: Meaning;
  unit?: string;
  writable?: boolean;
  secret?: boolean;
  level?: Level;
};

export type ActionSpec = {
  title: string;
  means?: ActionMeaning;
  input?: Schema;
  level?: Level;
  ready?: boolean;
};

export type WidgetSize = "mini" | "small" | "wide" | "large";

/** A small page that a plugin offers for a dashboard. */
export type WidgetSpec = {
  title: string;
  description?: string;
  view: string;
  sizes: WidgetSize[];
  config?: Schema;
  interactive?: boolean;
};

export type Thing = {
  id: string;
  title: string;
  area?: string;
  is?: Kind[];
  available?: boolean;
  picture?: { light: string; dark: string };
  view?: string;
  properties?: Record<string, Property>;
  actions?: Record<string, ActionSpec>;
  widgets?: Record<string, WidgetSpec>;
  values?: Record<string, unknown>;
};

export type ThingRef = { plugin: string; thing: string };

/** The portal keeps `config` without reading it. Its shape follows from `kind`. */
/** Where a person put a widget, in half cells from the left and from the top of its group. */
export type Spot = { x: number; y: number };

export type Widget = {
  id: string;
  kind: string;
  size: WidgetSize;
  thing?: ThingRef;
  at?: Spot;
  config: Record<string, unknown>;
};

export type Board = { id: string; name: string; columns?: number; widgets: Widget[] };

export type Shown = { plugin: string; level: Level; thing: Thing };

export type Me = { id: string; name: string; admin: boolean; language: string | null; look: Look | null; degrees: Degrees | null; hidden: Notice[]; weak: boolean; guarded: boolean };

export type Notice = "password" | "protection";

export type Passkey = { id: string; name: string; host: string; added: number; used: number | null };

export type Device = { id: string; name: string; level: Level; added: number; used: number };

export type Certificate = { own: boolean; names: string[]; keys: string[]; until: number };

export type Protection = { asksForCode: boolean; codesLeft: number; passkeys: Passkey[]; otherSessions: number };

export type StateOfHome = { settled: boolean; passkeys: boolean; version: string | null; me: Me | null };

export type AppLink = { id: string; name: string; view: boolean };

export type Manifest = {
  id: string;
  name: string;
  version: string;
  description: string;
  view: boolean;
  uses: { is: string; level: Level }[];
};

export type Found = {
  ticket: string;
  manifest: Manifest;
  source: string | null;
  installed: string | null;
};

export type Offer = { id: string; name: string; description: string; source: string };

export type Every = "never" | "day" | "week";

export type Choices = {
  database: string;
  backupPlace: string;
  backupEvery: Every;
  backupsKept: number;
};

export type Health = {
  state: "starting" | "running" | "degraded" | "failing" | "stopped";
  reason?: string;
};

export type Plugin = Choices & {
  manifest: Manifest;
  source: string | null;
  update: string | null;
  lastBackup: number | null;
  enabled: boolean;
  health: Health;
  numbers: {
    acts: number;
    failures: Record<string, number>;
    seconds: number;
    changes: number;
    events: number;
    starts: number;
    processor: number;
    memory: number;
    own: Record<string, number>;
  };
};

export type BackupFile = { name: string; bytes: number };

export type LogEntry = { at: string; level: string; text: string };

export type Span = {
  trace: string;
  hop: number;
  at: string;
  by: string;
  thing: string;
  what: string;
  millis: number;
  outcome: string;
};

export type Place = { id: string; name: string; kind: string };

export type Places = {
  databases: Place[];
  backupPlaces: Place[];
  kindsOfDatabases: string[];
  kindsOfBackupPlaces: string[];
};

export type Person = { id: string; name: string; role: string; guarded: boolean };

export type Target =
  | { on: "everything" }
  | { on: "plugin"; plugin: string }
  | { on: "area"; area: string }
  | { on: "is"; is: string }
  | { on: "thing"; plugin: string; thing: string };

export type Grant = Target & { level: Level };

export type Role = { id: string; name: string; grants: Grant[] };

export type AuditEntry = { at: string; by: string; what: string; on: string; outcome: string };
