# Open Home

Open Home is a local portal for the things in a home. Plugins bring the devices. The design is [ARCHITECTURE.md](ARCHITECTURE.md), and the code has to follow it.

## Map

Nested `AGENTS.md` files hold area rules and the closest one wins. This repo has none.

| Path | What | Stack | Skill | Risk |
| --- | --- | --- | --- | --- |
| `crates/app` | Use cases and ports: access, bus, plugins, people, backups | Rust | | auth, secrets |
| `crates/infrastructure` | Databases, processes, packages, folders | Rust | | secrets, files |
| `crates/server` | HTTP, sign-in, the frame of a plugin, wiring | Rust | | auth, input |
| `web` | The PWA | TypeScript | | screen |
| `docs` | Design and decisions | Markdown | | |

## Commands

```bash
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
pnpm -C web exec tsc --noEmit
pnpm -C web test
docker compose build
scripts/smoke.sh ghcr.io/ossa-org/open-home
apph check
```

The SDK comes from a tag of its repository. To try a change of the SDK first, add `--config 'patch."https://github.com/ossa-org/open-home-sdk".open-home-protocol.path="../open-home-sdk/crates/protocol"'` to a Cargo command, one for each crate.

A tag `v*` on `main` that names the version in `Cargo.toml` publishes the image for x86_64, ARM with 64 and 32 bits, and RISC-V, and drafts a release. Every night `main` becomes the image `nightly`, when it changed and CI passed.

## Rules

**Keep devices out of the kernel.** No type, name or branch for a kind of device. [Things and a bus](docs/decisions/things-and-a-bus.md).

**Take the words from the SDK.** `web/src/things/words.ts` is written by `OPEN_HOME_WRITE=1 cargo test -p open-home-server --test words`, and nobody edits it.

**Send everything over the bus.** Nothing goes around access, metrics and traces.

**Deny by default.** A new message, route or property states the level it needs, and a test proves the refusal.

**Put every outside system behind a port.** Each adapter passes the contract test of its port.

**Keep archives readable in both hosts.** A change of a document comes with an upgrade step and a round trip test. [Documents for storage](docs/decisions/documents-for-storage.md).

**Stay local.** No account and no cloud. The portal goes out only for the catalog and for packages, when an administrator asks, and to addresses a person sets. Nothing about the home is sent.

**Survive a restart at any moment.** A change of a plugin is written down first, and every step can be done twice. A new step comes with a test that cuts it off. It is in `crates/app/src/installs.rs`.

**Let a schema draw the settings.** A widget or an action of a plugin is set up with the form from its JSON Schema. The portal has no settings for one plugin.

**Keep every screen symmetric.** The bar has one button on each side and the name in the middle. Everything else is in the middle, or has a partner of the same size on the other side. Settings are titled cards (`web/src/settings/Group.tsx`): a row has its name on the left and one value on the right, and an action is the last row, as wide as the card. No button floats between cards. `web/src/boards/layout.ts` keeps each row of a dashboard in the middle.

**Say only what is needed.** A label names the thing and a button says what it does. There is no sentence that explains a heading, and a message is a few words.

**Keep one sidebar.** Dashboards, things with a view and settings are listed by the portal. A plugin view has no list of its own.

**Do not comment code.** Documentation comments on functions, types and modules are fine. Enum variants, fields, and lines inside a body get none.

**Keep the interface grey.** It follows the look of Open Robot and works on a phone and on a desktop.

## Boundaries

Do not print or commit a password, a key, a database or an archive.

## Git

Commit only when the person asks. Use a conventional commit subject.
