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
cargo llvm-cov --locked --workspace --fail-under-lines 92
pnpm -C web exec tsc --noEmit
pnpm -C web test
pnpm -C web test:coverage
pnpm -C web test:e2e
docker compose build
scripts/smoke.sh ghcr.io/ossa-org/open-home
apph check
```

The SDK comes from a tag of its repository. To try a change of the SDK first, add `--config 'patch."https://github.com/ossa-org/open-home-sdk".open-home-protocol.path="../open-home-sdk/crates/protocol"'` to a Cargo command, one for each crate.

A tag `v*` on `main` that names the version in `Cargo.toml` publishes the image for x86_64, ARM with 64 and 32 bits, and RISC-V, and publishes a release. Every night `main` becomes the image `nightly`, when it changed and CI passed.

## Rules

**Keep devices out of the kernel.** No type, name or branch for a kind of device. [Things and a bus](docs/decisions/things-and-a-bus.md).

**Take the words from the SDK.** `web/src/things/words.ts` is written by `OPEN_HOME_WRITE=1 cargo test -p open-home-server --test words`, and nobody edits it.

**Send everything over the bus.** Nothing goes around access, metrics and traces.

**Deny by default.** A new message, route or property states the level it needs, and a test proves the refusal.

**Ask again before protection changes.** A change of a password, of the second step or of passkeys takes the current password or an administrator, is written to the audit, and never puts a secret or a code in a log. A new way in goes through the same count of tries. [Sign-in](docs/decisions/sign-in.md).

**Need nothing at the start.** `docker compose up` is the whole install. A secret is made by the program at the first start, and no setting is required. Nothing from outside is needed either: no proxy, no certificate service.

**Put every outside system behind a port.** Each adapter passes the contract test of its port.

**Keep archives readable in both hosts.** A change of a document comes with an upgrade step and a round trip test. [Documents for storage](docs/decisions/documents-for-storage.md).

**Stay local.** No account and no cloud. The portal goes out only for the catalog and for packages, when an administrator asks, once a day for the version of each installed plugin, and to addresses a person sets. Nothing about the home is sent.

**Survive a restart at any moment.** A change of a plugin is written down first, and every step can be done twice. A new step comes with a test that cuts it off. It is in `crates/app/src/installs.rs`.

**Let a schema draw the settings.** A widget or an action of a plugin is set up with the form from its JSON Schema. The portal has no settings for one plugin.

**Keep every screen symmetric.** The bar has one button on each side and the name in the middle. Everything else is in the middle, or has a partner of the same size on the other side. Settings are titled cards (`web/src/settings/Group.tsx`): the title is on the left above the card, a row has its name on the left and one value on the right, and an action is the last row, as wide as the card. No button floats between cards. A dashboard is the exception: `web/src/boards/layout.ts` fills the whole width from the top left, with the same gap everywhere, and centres nothing.

**Say only what is needed.** A label names the thing and a button says what it does. There is no sentence that explains a heading, and a message is a few words.

**Show the shape of what is being read.** A list that is not here yet is drawn with `web/src/Skeleton.tsx`, and the reason takes its place when it cannot be read.

**Translate every word.** Words of the interface go through `t` from `web/src/i18n`, with the English text as the key, and a message of the portal goes through `heard`. A new one is added to every file in `web/src/i18n`. The tests there find what is missing.

**Read and change through the query client.** A read is `useLoad` and a change is `useWork` (`web/src/hooks.ts`), which reads the screen again by itself. The stream of things in `web/src/things/store.ts` is the one exception. A short message is a `toast`, and a problem in a dialog stays in the dialog.

**Keep one sidebar.** Dashboards, things with a view and settings are listed by the portal. A plugin view has no list of its own.

**Do not comment code.** Documentation comments on functions, types and modules are fine. Enum variants, fields, and lines inside a body get none.

**Style with Tailwind.** What an element looks like is written on it. A look that returns on several screens, such as a button or a field, is a name in `web/src/styles.ts`. `web/src/styles.css` keeps only what depends on something around it: the faces of widgets by their size, rows next to each other, the sidebar, and the parts of a form that the browser draws.

**Take colours from the theme.** A colour on the screen is one of the properties that a theme gives, or is mixed from them in `web/src/styles.css`, where Tailwind gets its names for them: `bg-tile`, `text-soft`. There is no other palette. The first theme, Graphite, is grey and follows the look of Open Robot. What removes something is `danger`: the text of the button that asks, and the whole button that does it. How to make one is in [web/src/look](web/src/look/README.md). Only a change of the theme or the mode fades the screen.

**Test what broke.** A fix comes with a test that fails without it, and the test plays what the person and the plugin do, in order. `pnpm -C web test:coverage` reports coverage with Istanbul and holds the line set in `web/vitest.config.ts`, which only goes up. `cargo llvm-cov` does the same for Rust, with the line in `.github/workflows/ci.yml`. A test of a screen talks to the portal of `web/src/testing/portal.tsx`, and `web/e2e` uses a real one that starts on this computer, without a container.

## Boundaries

Do not print or commit a password, a key, a database or an archive.

## Git

Commit only when the person asks. Use a conventional commit subject.
