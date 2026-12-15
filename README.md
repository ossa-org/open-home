<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/banner-dark.svg">
  <img src="docs/images/banner-light.svg" width="100%" alt="Open Home. The things in your home, in one place. A lamp, a speaker, a robot and a thermostat let go of lines that lead far away, and connect to the Open Home mark, a house with a person in it, instead.">
</picture>

On your own machine. No account, no cloud.

[![CI](https://github.com/ossa-org/open-home/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/ossa-org/open-home/actions/workflows/ci.yml)
[![Licence](https://img.shields.io/badge/Licence-MIT%20or%20Apache--2.0-555?labelColor=333)](#license)
[![Runs in](https://img.shields.io/badge/Runs%20in-Docker-555?labelColor=333)](#getting-started)

[Why](#why) · [How it works](#how-it-works) · [What it does](#what-it-does) · [Plugins](#plugins) · [Getting started](#getting-started) · [Contributing](#contributing)

</div>

## Why

Each maker of a lamp or a robot has an app of its own, and often an account and a server far away to go with it. The things are in your home, and the way to them leads outside.

Open Home is a portal that runs on a machine you own. Plugins bring the devices, you put them on dashboards, and you decide who may use what. Nothing about your home is sent anywhere.

## How it works

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/how-dark.svg">
  <img src="docs/images/how-light.svg" alt="You open Open Home on a phone or in a browser. Open Home checks who may do what and talks to the plugins, which speak to your devices. All of it stays inside your home network.">
</picture>

| 1. Start | 2. Add | 3. Arrange | 4. Share |
| :---: | :---: | :---: | :---: |
| One container, with nothing to configure | A plugin brings the devices it knows | You put their controls on a dashboard | Each person sees only what you allow |

The portal knows nothing about lamps or robots. A plugin describes its things, and the portal draws the controls from that. Every message passes one gate that checks access and measures it.

The server is Rust and the interface is React. [ARCHITECTURE.md](ARCHITECTURE.md) has the details, and the [decisions](docs/decisions/README.md) say why it is built this way.

## What it does

### Put your home on a dashboard

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/board-dark.jpg">
  <img src="docs/images/board-light.jpg" alt="A dashboard: the map of a robot, the robot with its controls, its battery, and two buttons, under the heading Living room">
</picture>

Every person has dashboards of their own. The first one shows everything until you change it. Choose the pencil to edit it, or the plus beside **Dashboards** for another.

| Widget | What it does |
| --- | --- |
| Component | Shows a lamp or a robot with its state. You choose what a tap does and which buttons it has |
| Button | Does one action or several, such as "clean the kitchen and turn off the lamp" |
| Value | One number, switch or slider |
| From a plugin | A small page of its own, such as the map of a robot |
| Group | A name for the widgets under it. It takes them along when you move it |

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/edit-dark.jpg">
  <img src="docs/images/edit-light.jpg" alt="The same dashboard while it is edited: widgets lie on a grid of dots, each with a button to remove it and one to resize it, and a bar below sets the number of columns">
</picture>

While you edit, drag a widget to where you want it, on a phone after a short press. It stays in its column and moves up to the one above, so the gaps are always the same. With the bar below you choose how many columns the grid has: fewer make larger widgets, and the middle of the bar arranges them for you again. Its lower corner changes the size of a widget, and a tap opens its settings with a preview. A phone shows the same widgets one after the other.

### Open the whole thing

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/plugin-dark.jpg">
  <img src="docs/images/plugin-light.jpg" alt="Open Robot inside Open Home, with the map of a home and the controls of the robot">
</picture>

A plugin can bring a page of its own. It opens from the sidebar, in your theme, your language, and degrees Celsius or Fahrenheit.

### Decide who may use what

A role says what a person may view, control or manage: a plugin, an area, or one thing. Nothing is open by default, and what somebody may not see is not there for them.

### Keep strangers out

Passwords are hashed with Argon2id, and one that is easy to guess is refused. Each try has to solve an [ALTCHA](https://altcha.org) puzzle, in the browser and without a service outside. Everything goes over HTTPS, and plain HTTP leads there. On top of that every person can switch on codes from an authenticator app, with recovery codes to write down, or use passkeys.

### Make it yours

Light or dark, in one of six themes. A theme is one file with colours, and [a new one](web/src/look/README.md) is a copy of it.

### Keep your data

It is in a SQLite file, or in Postgres when you prefer. Plugins are backed up on a schedule, and a backup also opens in the standalone app of that plugin.

### Survive a restart

The container can be stopped at any time, also in the middle of an install or an update. Open Home goes on from there. An update that does not run is taken back, with the data from before it.

## Plugins

| Plugin | Devices | State |
| --- | --- | --- |
| [Open Robot](https://github.com/ossa-org/open-robot) | Roomba and Braava robots | In the catalog, for x86_64, ARM and RISC-V |
| [Open Hue](https://github.com/ossa-org/open-hue) | Philips Hue lights, through the bridge at home | In the catalog, for x86_64, ARM and RISC-V |
| [Open Weather](https://github.com/ossa-org/open-weather) | The weather, the air and warnings, from providers you choose | In the catalog, for x86_64, ARM and RISC-V |
| [Open MikroTik](https://github.com/ossa-org/open-mikrotik) | Traffic, ports and load of a MikroTik router | In the catalog, for x86_64, ARM and RISC-V |

Open Robot is also a desktop app that runs on its own, without Open Home.

To write a plugin, start with the [SDK](https://github.com/ossa-org/open-home-sdk). To list it in the catalog, add it to [catalog.json](catalog.json) in a pull request.

## Getting started

On Linux, one line in a terminal:

```bash
curl -fsSL https://github.com/ossa-org/open-home/releases/latest/download/install.sh | sudo sh
```

It ends with the address to open. Choose a name and a password there, and you are in. Keys, certificate and all other secrets are made at the first start, and there is nothing to fill in.

`sudo open-home` opens a menu to update, give somebody a new password, read the log or remove it. An update keeps everything, and when the new version does not start, the one before comes back.

It needs systemd and Debian 12, Ubuntu 22.04 or newer, on x86_64, ARM with 64 or 32 bits, or RISC-V.

### With Docker

On macOS, Windows, a NAS, or when you prefer containers, take [compose.yaml](compose.yaml) and start it:

```bash
curl -fsSLO https://github.com/ossa-org/open-home/releases/latest/download/compose.yaml
docker compose up -d
```

Then open `https://<address of the machine>:8443`. To update, run `docker compose pull` and `docker compose up -d`.

On Linux, let plugins find devices by themselves, by putting the container straight on your network. Download `compose.linux.yaml` from the same place, and:

```bash
docker compose -f compose.yaml -f compose.linux.yaml up -d
```

Without it, and on macOS and Windows, Docker keeps broadcasts of your network away from the container. Plugins then have to ask for devices one address at a time. Open Robot does, in the networks that home routers come with, and takes an address you type for the others.

### Good to know

- The browser warns once, because the portal made its certificate itself. With a certificate of your own, or behind a reverse proxy, it does not.
- Keep a copy of `secret.key`, which is in `/var/lib/open-home`, or in `/data` of the container. Saved database addresses and the codes of two-step sign-in cannot be read without it, and it is in no backup.
- To install Open Home as an app on a phone, a browser asks for a certificate it trusts. Without one, open the same address in the browser.

### Adding a plugin

Choose **Add plugin** and take one from the catalog, paste the address of its repository, or drop a package on the page as a file. The first two need a release of the plugin.

A package from a file is how you try a plugin that you are building. Drop the next build the same way, with the same version or another. It replaces only the program: the settings, the data and the dashboards stay, after a backup. A new build that does not start is taken back, with the data as it was. A plugin from a file gets no updates from a repository until you add it by its address again.

Open Home checks that it fits this version and your machine before you can install it, and takes it away again when it does not run. Its database and backup place can be chosen there, or changed later. A plugin is somebody else's code inside your network, so install only what you trust.

### Open to the internet

A VPN such as Tailscale keeps the portal off the internet and is the safest way to reach it from outside. To open it to everybody anyway:

1. Create the first account before it can be reached from outside.
2. Put a reverse proxy in front, under a domain name. It connects to `https://<address of the machine>:8443`, or to the same port with plain HTTP when it sends `X-Forwarded-Proto: https`. It has to pass on the `Host` header.
3. Let only the proxy reach the port of the portal.
4. Under **Settings, You**, switch on two-step sign-in, and have everybody else do the same. A passkey signs in without a password or a code. It belongs to the domain name, and the password stays a way in beside it.

Somebody who lost their phone and their recovery codes gets in again when an administrator resets their protection under **People**. When nobody can, this gives a person a new password and takes their two-step sign-in and passkeys away:

```bash
sudo open-home password Ala
```

With Docker:

```bash
docker compose stop
docker compose run --rm open-home recover Ala
docker compose up -d
```

### The certificate

The portal makes two at the first start and renews them by itself, with new keys. One is signed with ML-DSA, which a quantum computer cannot forge. The other has an ECDSA key, for browsers and proxies that do not know ML-DSA yet, which today is every browser. Each gets the best one it understands.

The keys of a connection are agreed with ML-KEM and X25519 together wherever the other side can. Only TLS 1.3 is spoken.

Under **Settings, System** an administrator can renew the certificate at any time, or use another one from a file. The portal does not renew that one.

### Settings

None of these is needed. Without Docker they go into `sudo systemctl edit open-home`, under `[Service]`, as `Environment=NAME=value`.

| Setting | What it does |
| --- | --- |
| `OPEN_HOME_PORT` | The port of the portal, `8443` by default, for `docker compose` |
| `OPEN_HOME_ADDRESS` | Where it listens, `0.0.0.0:8443` by default |
| `OPEN_HOME_DATABASE` | `postgres://...` for the portal's own data instead of the SQLite file |
| `OPEN_HOME_DATABASE_PASSWORD_FILE` | A file with the password of that database, instead of one in the address |
| `OPEN_HOME_BACKUPS` | The folder of the first backup place, `/backups` in the container |
| `OPEN_HOME_METRICS_TOKEN` | Opens `/metrics` for Prometheus, with this as the bearer token |
| `OPEN_HOME_CATALOG` | The address of another catalog, a file like [catalog.json](catalog.json) |
| `OPEN_HOME_PLAIN_SOURCES` | `yes` allows repositories over plain HTTP, for a server in your own network |

### Nightly

Every night the newest `main` becomes an image, when something changed. This gets it, and updates it later:

```bash
export OPEN_HOME_TAG=nightly
docker compose pull
docker compose up -d
```

Make a backup first. An older version may not read the data of a newer one.

### Postgres

**To use Postgres for everything**, run this. Its password is made at the first start:

```bash
docker compose -f compose.yaml -f compose.postgres.yaml up -d
```

On Linux, `-f compose.linux.yaml` goes with it as well. A Postgres server you already have is added under **Settings, System** instead.

Each plugin can be moved to a database added there, and back.

## Contributing

You need Rust 1.94 or newer, Node 22 or newer, and pnpm 12. The checks are in [AGENTS.md](AGENTS.md#commands).

| Document | What it is for |
| --- | --- |
| [ARCHITECTURE.md](ARCHITECTURE.md) | The parts, the bus, the flows, the data |
| [AGENTS.md](AGENTS.md) | Rules for people and agents changing the repo |
| [Things and a bus](docs/decisions/things-and-a-bus.md) | Why components describe themselves instead of having a fixed type |
| [Plugins as processes](docs/decisions/plugins-as-processes.md) | How a plugin runs, and how it is kept apart |
| [Documents for storage](docs/decisions/documents-for-storage.md) | Why a plugin never speaks SQL, and how a backup moves between an app and a plugin |
| [Sign-in](docs/decisions/sign-in.md) | How an account is protected, and what was left out |
| [HTTPS](docs/decisions/https.md) | Where the certificate comes from, and why there is one port |
| [One app, two hosts](docs/decisions/one-app-two-hosts.md) | How an app is both standalone and a plugin, and which repository holds what |

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the work by you, as defined in the Apache-2.0 license, shall be dual licensed as below, without any additional terms or conditions.

## License

Open Home is a project of [OSSA](https://github.com/ossa-org), Open Source Software Anything.

Licensed under either of

- MIT license ([LICENSE-MIT](LICENSE-MIT) or <https://opensource.org/license/mit>)
- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or <https://www.apache.org/licenses/LICENSE-2.0>)

at your option. SPDX: `MIT OR Apache-2.0`.

## Contributors

Everyone who has changed something here. A report about a device or a plugin counts just as much.

<a href="https://github.com/ossa-org/open-home/graphs/contributors">
  <img src="https://contrib.rocks/image?repo=ossa-org/open-home&columns=12&max=100" alt="The people who have contributed to Open Home">
</a>
