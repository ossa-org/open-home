# One app, two hosts

## Context

Every app has to run standalone and as a plugin: open-robot now, open-hue next. The two versions must not drift apart, and the standalone app must not need the portal.

## Decision

An app is a hexagon with two hosts around it. The hosts hold wiring and nothing else.

```mermaid
flowchart TB
  ui[Interface] --> host{Host}
  host --> desktop[Desktop: Tauri, SQLite file]
  host --> plugin[Plugin: bus, documents of the portal]
  desktop & plugin --> api[Use cases of the app]
  api --> device[Device protocol: MQTT, Hue API]
```

What both hosts of every app need is in an SDK with a repository of its own.

| Repository | Holds |
| --- | --- |
| `open-home` | The portal |
| `open-home-sdk` | Rust: `protocol`, `documents` with the archive, `plugin` with a fake portal for tests. Later TypeScript: `host` and `ui` with the shared look, once a second app shows what is common |
| `open-robot`, `open-hue` | One app each, with both hosts and the release of both |
| `open-home-plugin-template` | A starting point, taken from open-robot and open-hue once both work |

The portal uses `protocol` and `documents` from the SDK too, so both sides of the bus share one definition. The SDK is versioned by tags, and the protocol has a version of its own that both sides compare in `hello`.

## Rejected

- **The SDK inside `open-home`.** A standalone app would depend on the portal's repository and its release cycle.
- **A template first.** With one app there is no telling what is common and what belongs to robots.
- **Two repositories for each app.** The versions would drift.

## Consequences

- A change of the protocol touches the SDK first, then the portal and the apps.
- An old plugin keeps working as long as the portal speaks its protocol version.
- The SDK has to be public before an app that uses it can be built from its repository.
