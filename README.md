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

Every person has dashboards of their own. The first one shows everything until you change it. Choose the pencil to edit it, or the plus beside **Dashboards** for another.

| Widget | What it does |
| --- | --- |
| Component | Shows a lamp or a robot with its state. You choose what a tap does and which buttons it has |
| Button | Does one action or several, such as "clean the kitchen and turn off the lamp" |
| Value | One number, switch or slider |
| From a plugin | A small page of its own, such as the map of a robot |

Each has a size, and settings with a preview. Drag a widget to move it, on a phone after a short press.

### Decide who may use what

A role says what a person may view, control or manage: a plugin, an area, or one thing. Nothing is open by default, and what somebody may not see is not there for them.

### Keep your data

It is in a SQLite file, or in Postgres when you prefer. Plugins are backed up on a schedule, and a backup also opens in the standalone app of that plugin.

### Survive a restart

The container can be stopped at any time, also in the middle of an install or an update. Open Home goes on from there. An update that does not run is taken back, with the data from before it.

## Plugins

| Plugin | Devices | State |
| --- | --- | --- |
| [Open Robot](https://github.com/ossa-org/open-robot) | Roomba and Braava robots | In the catalog. It has no release yet, so it has to be [built and uploaded](#adding-a-plugin) |

An app like this also runs on its own, without Open Home.

To write a plugin, start with the [SDK](https://github.com/ossa-org/open-home-sdk). To list it in the catalog, add it to [catalog.json](catalog.json) in a pull request.

## Getting started

There is no release of Open Home yet, so Docker builds it from this repository the first time. It runs on x86_64, ARM with 64 or 32 bits, such as a Raspberry Pi, and RISC-V:

```bash
git clone https://github.com/ossa-org/open-home.git
cd open-home
docker compose up -d
```

On Linux, let plugins find devices by themselves, by putting the container straight on your network:

```bash
docker compose -f compose.yaml -f compose.linux.yaml up -d
```

Without it, and on macOS and Windows, you type the address of a device. Docker keeps broadcasts of your network away from a container there.

Open `http://<address of the machine>:8080`, choose a name and a password, and you are in.

Two things to know:

- Keep a copy of `/data/secret.key`. Saved database addresses cannot be read without it, and it is in no backup.
- To install Open Home as an app on a phone, a browser asks for HTTPS, which a reverse proxy or Tailscale gives you. Without it, open the same address in the browser.

### Adding a plugin

Choose **Add plugin** and take one from the catalog, paste the address of its repository, or upload a package as a file. The first two need a release of the plugin.

Until Open Robot has one, build its package on the machine Open Home runs on, and upload the `.tar.gz` from the folder `package`:

```bash
git clone https://github.com/ossa-org/open-robot.git
cd open-robot
docker build -f crates/plugin/Dockerfile --output type=local,dest=package .
```

Open Home checks that it fits this version and your machine before you can install it, and takes it away again when it does not run. Its database and backup place can be chosen there, or changed later. A plugin is somebody else's code inside your network, so install only what you trust.

### Settings

| Setting | What it does |
| --- | --- |
| `OPEN_HOME_PORT` | The port of the portal, `8080` by default. This one goes into `.env` |
| `OPEN_HOME_ADDRESS` | Where it listens, `0.0.0.0:8080` in the container |
| `OPEN_HOME_DATABASE` | `postgres://...` for the portal's own data instead of the SQLite file |
| `OPEN_HOME_BACKUPS` | The folder of the first backup place, `/backups` in the container |
| `OPEN_HOME_METRICS_TOKEN` | Opens `/metrics` for Prometheus, with this as the bearer token |
| `OPEN_HOME_CATALOG` | The address of another catalog, a file like [catalog.json](catalog.json) |
| `OPEN_HOME_PLAIN_SOURCES` | `yes` allows repositories over plain HTTP, for a server in your own network |

### Nightly

Every night the newest `main` becomes an image, when something changed. To run it, put `OPEN_HOME_TAG=nightly` into `.env`, and use this to get it and to update it:

```bash
docker compose pull
docker compose up -d
```

Make a backup first. An older version may not read the data of a newer one.

### Postgres

**To use Postgres for everything**, put `POSTGRES_PASSWORD=...` into `.env` and run:

```bash
docker compose -f compose.yaml -f compose.postgres.yaml up -d
```

On Linux, `-f compose.linux.yaml` goes with it as well. A Postgres server you already have is added under **Settings, Storage** instead.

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
| [One app, two hosts](docs/decisions/one-app-two-hosts.md) | How an app is both standalone and a plugin, and which repository holds what |

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the work by you, as defined in the Apache-2.0 license, shall be dual licensed as below, without any additional terms or conditions.

## License

Open Home is a project of [OSSA](https://github.com/ossa-org), Open Source Software Anything.

Licensed under either of

- MIT license ([LICENSE-MIT](LICENSE-MIT) or <https://opensource.org/license/mit>)
- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or <https://www.apache.org/licenses/LICENSE-2.0>)

at your option. SPDX: `MIT OR Apache-2.0`.
