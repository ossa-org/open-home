# Architecture

The design the code follows. What is marked **later** has a place in it and is not built.

## Bird's-eye view

The portal is a small kernel. It connects parts and knows nothing about lamps or robots. Everything about a device lives in a plugin.

```mermaid
flowchart LR
  subgraph browser[Browser, phone or desktop]
    pwa[Dashboards]
    view[Plugin view in a sandbox]
  end
  subgraph container[Open Home container]
    http[HTTP and sign-in]
    subgraph kernel[Kernel]
      guard[Access]
      bus[Bus]
      meter[Observability]
      docs[Documents]
      life[Plugin lifecycle]
    end
    robot[open-robot]
    hue[open-hue]
  end
  db[(SQLite or Postgres)]
  vault[(Backup place)]
  pwa --> http --> guard --> bus
  view --> http
  bus <--> robot
  bus <--> hue
  bus --- meter
  bus --- docs --> db
  docs --> vault
  life --> robot & hue
  robot <-- MQTT over TLS --> roomba[Roomba]
  hue <-- HTTPS and SSE --> bridge[Hue Bridge]
```

Every message passes the same gate: who is asking, may they, how long did it take. Access, metrics and traces are therefore written once, and a plugin cannot forget them.

The same program runs in a container and, on Linux, without one. `scripts/install.sh` puts it in `/opt/open-home`, keeps the data in `/var/lib/open-home` and lets systemd start it. It is also the menu behind `sudo open-home`. The packages for it come from the target `package` of the `Dockerfile`, built on the oldest Debian they have to run on.

## Things

A plugin publishes things. A thing describes itself, after the [W3C Thing Description](https://www.w3.org/TR/wot-thing-description11/):

| Part | Meaning | Example |
| --- | --- | --- |
| `properties` | What it is like now. Kept, the last value wins | `brightness: 60` |
| `actions` | What it can be asked to do. Has an answer | `clean`, `identify` |
| `events` | What just happened. Not kept | `button.pressed` |

Each part carries a JSON Schema. The portal draws a control from the schema alone, so it can show a thing nobody has thought of yet.

```json
{
  "id": "lamp-7",
  "title": "Reading lamp",
  "area": "Living room",
  "is": ["light"],
  "properties": {
    "on": { "type": "boolean", "means": "on-off" },
    "brightness": { "type": "number", "minimum": 0, "maximum": 100, "unit": "percent", "means": "level" },
    "effect": { "type": "string", "enum": ["none", "candle", "fire"] }
  }
}
```

`is` and `means` are optional words from an open vocabulary. A known word gives a better control, such as a colour wheel, and lets plugins work with each other's things. An unknown word is ignored and never an error.

| Schema | Control |
| --- | --- |
| `boolean` | Switch |
| `number` with limits | Slider |
| `enum` | Choice |
| Read only | Value with its unit |
| Action without input | Button |
| Action with input | Form |

A plugin that needs more has a view of its own, which opens from the sidebar and from the thing.

## Dashboards

Every person has dashboards of their own. Until somebody changes the first one, it shows all they may see. A widget holds its kind, its size, a thing and a `config` that the portal keeps without reading. A saved widget gives nobody a right: each action goes over the bus and is checked there.

| Kind | Drawn from |
| --- | --- |
| `card` | The picture, state and actions of a thing |
| `button` | A list of steps. A step calls an action or writes a property, with its input filled in |
| `value` | One property and its schema |
| `heading` | The name of a group. Its widgets are the ones after it, and they move with it |
| `view` | A page of the plugin, named in `widgets` of the thing, in the sandbox of every plugin view |

The settings of an action or of a plugin's widget are a form made from their JSON Schema, so a plugin gets them without code in the portal. The choices can change with the thing, such as the rooms of a robot. A widget whose thing is away keeps its place.

The places are worked out in `web/src/boards/layout.ts` from the order and the sizes, so one dashboard fits a phone and a wall. The columns fill the whole width, the gaps are all the same, and widgets begin at the top left. Once a person moves a widget, the dashboard keeps its number of columns and the column of each widget, and every widget moves up as far as it can. The cells grow with the screen. Where they would become too small, as on a phone, the places come from the order again, which follows the places from the top and the left.

A page of a plugin, whole or as a widget, wears the theme and the mode of the portal, speaks its language, and is told whether the person reads Celsius or Fahrenheit. Plugins send what they measured, and only the screen converts it. It cannot reach the portal, so `web/src/PluginFrame.tsx` gives it these in the name of its frame, and in a message when they change. A widget can ask with the message `{ openHome: 1, open: true }` for the page of its thing, and is heard only right after a person touched it. The plugin brings its icon as `icon.svg`, of which the portal uses the shape and colours it as its own icons, and its words as `languages/<language>.json` beside its page. The contract is in the [SDK](https://github.com/ossa-org/open-home-sdk#look-and-language).

## The bus

| Message | Delivery |
| --- | --- |
| Property changed | Last value wins. A slow reader gets the newest value and skips the ones between |
| Event | At most once. A reader that falls behind is told that it missed some |
| Action | Request and answer, with a deadline and an id, so a repeated request runs once |

A message names its `thing`, its `at`, its `by` (the person or plugin behind it) and its `trace`. An action started by an event keeps the trace of that event, which makes a loop between two automations visible and lets the bus cut it after 16 steps.

On the wire it is [JSON-RPC 2.0](https://www.jsonrpc.org/specification), one message per line, over a Unix socket. The plugin opens the connection.

| Plugin to portal | Portal to plugin |
| --- | --- |
| `hello` with the protocol version | `welcome` with the settings |
| `things.put`, `things.remove` | `act`: call an action or write a property |
| `properties.set`, `event.emit` | `seen`: something changed on a thing it watches |
| `watch`, `act` on things of others | `archive.import` |
| `documents.get`, `documents.list`, `documents.apply` | `stop` |
| `metric` | `ping` |

A log line is a line on the error output of the process.

The transport is a port. A TLS socket for a plugin on another machine can be added without a change to a message.

### Protocols of devices

The kernel speaks none. MQTT, Zigbee, Z-Wave, Matter, Bluetooth, HTTP and SSE are adapters inside plugins. A plugin can also offer a protocol to others: a Zigbee plugin publishes a radio as a thing with the actions `send` and `permit-join`, and another plugin with permission uses it.

## Access

Access is decided on the bus, so it is the same for a dashboard, a plugin view and another plugin.

- A **principal** is a person or a plugin. Both are checked by the same rule.
- A **role** holds grants. A grant is a level on a plugin, an area or one thing.
- The **levels** are `view`, `control` and `manage`, and each includes the one before it. A property or an action names the level it needs. Without one, reading takes `view` and everything else takes `control`.
- Nothing is open by default. A thing a person may not see is absent, not greyed out.
- A plugin owns its own things. Those of others it has to ask for in its manifest, and an administrator answers when installing it.
- Later: when a plugin acts for a person, the message carries both, and both need the right.

### Sign-in

A person signs in with a password and, when they switched it on, a code, or with a passkey alone. The first step gives a sealed pass instead of a session when a code is still missing. Everything about it is in `crates/app/src`: `people.rs` for the flow, `secrets.rs` for hashes, `attempts.rs` for waiting, `puzzle.rs`, `codes.rs` and `guards.rs` for the rest. `crates/server/src/guard.rs` holds the cookies, and `crates/server/src/door.rs` the port with HTTPS. [HTTPS](docs/decisions/https.md). The reasons are in [Sign-in](docs/decisions/sign-in.md).

### Devices

A client that is not a browser, such as a pocket computer or a phone app, has a P-256 key of its own and is let in by a person who types the six symbols it shows. It then signs a pass of the home to get a token for an hour, and the token reaches only things, changes, act and the device itself, with the rights of the role of its person lowered to the level of the device. The code is in `crates/app/src`: `pairing.rs` for the texts and the signatures, `identity.rs` for the key of the home, and `devices.rs` for the window, the tickets, the devices and the tokens. `crates/server/src/devices.rs` holds the routes and `guard.rs` the extractor for a person or a device. The protocol is in [Devices](docs/devices.md), and the reasons in [Devices](docs/decisions/devices.md).

## Observability

Every plugin gets this without writing code, because it is measured at the bus and at the process.

| Signal | What | Where it goes |
| --- | --- | --- |
| Metrics | Calls, errors, duration, queue length, reconnects, restarts, CPU and memory per plugin | The plugin's page, and `/metrics` for Prometheus |
| Traces | One trace from a tap through the bus to the answer of the plugin | The last ones in the portal. Later also OTLP |
| Logs | Lines with a level, the plugin and the trace | The plugin's page, and the output of the container as JSON |
| Audit | Who did what to which thing, and every refusal | The portal's documents |
| Health | `starting`, `running`, `degraded`, `stopped`, with the reason | The plugin's page, and `/health` |

The SDK adds metrics of the plugin's own. Labels are limited to the names in the manifest, so a device id cannot blow up the number of series. A value whose schema says `secret` never reaches a log, a trace or the audit. Nothing leaves the machine unless an address is set.

## Plugin lifecycle

1. An administrator takes a plugin from the catalog, gives the address of a repository or uploads a file. The portal finds the latest release and the package for its system.
2. It checks the checksum, unpacks the package aside and checks that it fits.
3. The administrator sees what the plugin asks for, and chooses its database and backup place.
4. The plugin starts as its own system user and says `hello`. When it does not become healthy, it is taken away again.

Once a day the portal asks the repository of each plugin for its latest version. An administrator sees that there is an update, and nothing is downloaded or installed before they say so. An update makes a backup first. When the new version does not become healthy, the old version and its data come back.

### What fits

| Check | When |
| --- | --- |
| The release has a package for this system, with the right checksum | Before it is unpacked |
| The manifest speaks this protocol, and `openHome` is not newer than this portal | Before it can be installed |
| The program is made for this processor | Before it can be installed |
| The repository holds the plugin that the catalog names, and an installed plugin keeps its repository | Before it can be installed |
| It starts, says `hello` and answers | While it is installed |

### Restarts

An install, an update and a removal are written down in the portal's documents before they begin, with the step they are at: placing, trying, returning or leaving. Each step can be done twice with the same result. After a restart the portal goes on from the step that was written down, so one whole version is in place in the end, with the data that belongs to it. The data from before an update waits in a room of its own in the same database until the new version runs.

Every minute the portal brings each plugin to where it should be. It starts one whose database was late, and fetches a package again when it is gone or made for another processor.

### The catalog

The catalog is [catalog.json](catalog.json) in this repository: an id, a name, a description and the address of a repository for each plugin. The portal reads it from GitHub when an administrator opens the plugins, at most once an hour, and ships with a copy for when there is no network. It says where a plugin is and nothing about whether it fits, because only the package can tell.

## Data stores

| Data | Home |
| --- | --- |
| People, roles, sessions, dashboards, plugins, audit | Documents of the portal |
| The certificate, sealed | Documents of the portal, not part of an archive |
| Two-step sign-in and passkeys | Documents of the portal, not part of an archive |
| Documents of a plugin | The database chosen for it, by default the portal's |
| Packages | `/data/plugins` |
| The key that seals database addresses and the secrets of two-step sign-in | `/data/secret.key`, not part of a backup |
| Backups | A backup place: a folder at first |

The database, the backup place, the package source and the transport are ports. Each adapter passes the one contract test of its port.

## Layers

| Crate | Holds | Depends on |
| --- | --- | --- |
| `protocol`, in the SDK | Things, access, messages | Nothing |
| `documents`, in the SDK | Documents, archives, SQLite and Postgres | Nothing |
| `app` | Use cases and ports | `protocol`, `documents` |
| `infrastructure` | Databases, processes, packages, backup places | `app` |
| `server` | HTTP, sign-in, the plugin view, wiring | All |
| `web` | The PWA | The HTTP API only |

## Invariants

- The kernel names no kind of device.
- A plugin reaches the portal through the bus only.
- A plugin view runs in an opaque origin, without the person's session.
- No message skips access or metrics.
- A backup of a plugin and an export of its standalone app are the same file.
- A new database needs no change in any plugin.

## Tests

| Level | What it proves |
| --- | --- |
| Domain | Access rules and schemas, also with generated input |
| Contract | One suite that every database, backup place and transport passes |
| Conformance | One suite that every plugin passes, shipped with the SDK |
| Round trip | Standalone to plugin to standalone gives the same documents |
| End to end | Install, use, refuse, back up, restore and update in the real container, on SQLite and on Postgres |
