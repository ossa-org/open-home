# Open Home

One place for the things in your home, on your own machine. A bare portal in a container: you add plugins by the address of their repository, put their components on your dashboards, and decide who may use what.

No account, no cloud. The same apps also run on their own, without Open Home.

## Install

You need Docker. On Linux:

```bash
git clone https://github.com/ossa-org/open-home.git
cd open-home
docker compose up -d
```

On macOS and Windows the last line is:

```bash
docker compose -f compose.yaml -f compose.desktop.yaml up -d
```

Docker keeps broadcasts of your network away from a container there. Plugins then do not find devices by themselves, and you type the address of the device.

Open `http://<address of the machine>:8080`, choose a name and a password, and you are in. There is nothing to configure: the database is a SQLite file and a backup is made every day.

**To add a plugin**, choose **Add plugin** and take one from the catalog, or paste the address of its repository. A package can also be uploaded as a file. Open Home checks that it fits this version and your machine before you can install it, and takes it away again when it does not run. Its database and backup place can be chosen there, or changed later.

The container can be stopped at any time, also in the middle of an install or an update. Open Home goes on from there when it starts again.

**To make a dashboard**, choose the pencil on the first one, which shows everything at first, or the plus beside **Dashboards** for another. A widget is one of these:

| Widget | What it does |
| --- | --- |
| Component | Shows a lamp or a robot with its state. You choose what a tap does and which buttons it has |
| Button | Does one action or several, such as "clean the kitchen and turn off the lamp" |
| Value | One number, switch or slider |
| From a plugin | A small page of its own, such as the map of a robot |

Each has a size, and settings with a preview. Drag a widget to move it, on a phone after a short press.

**To use Postgres for everything**, put `POSTGRES_PASSWORD=...` into `.env` and run:

```bash
docker compose -f compose.yaml -f compose.postgres.yaml up -d
```

This one is for Linux. On macOS and Windows, add a Postgres server under **Settings, Storage** instead.

Each plugin can be moved to a database added there, and back.

**On a phone**, open the same address. To install it as an app, a browser asks for HTTPS, which a reverse proxy or Tailscale gives you.

| Setting | What it does |
| --- | --- |
| `OPEN_HOME_ADDRESS` | Where it listens, `0.0.0.0:8080` in the container |
| `OPEN_HOME_DATABASE` | `postgres://...` for the portal's own data instead of the SQLite file |
| `OPEN_HOME_BACKUPS` | The folder of the first backup place, `/backups` in the container |
| `OPEN_HOME_METRICS_TOKEN` | Opens `/metrics` for Prometheus, with this as the bearer token |
| `OPEN_HOME_CATALOG` | The address of another catalog, a file like [catalog.json](catalog.json) |
| `OPEN_HOME_PLAIN_SOURCES` | `yes` allows repositories over plain HTTP, for a server in your own network |

Keep a copy of `/data/secret.key`. Saved database addresses cannot be read without it, and it is in no backup.

## Documents

| Document | What is in it |
| --- | --- |
| [ARCHITECTURE.md](ARCHITECTURE.md) | The parts, the bus, the flows, the data |
| [Things and a bus](docs/decisions/things-and-a-bus.md) | Why components describe themselves instead of having a fixed type |
| [Plugins as processes](docs/decisions/plugins-as-processes.md) | How a plugin runs, and how it is kept apart |
| [Documents for storage](docs/decisions/documents-for-storage.md) | Why a plugin never speaks SQL, and how a backup moves between an app and a plugin |
| [One app, two hosts](docs/decisions/one-app-two-hosts.md) | How an app is both standalone and a plugin, and which repository holds what |

To list a plugin in the catalog, add it to [catalog.json](catalog.json) in a pull request.

To write a plugin, start with the [SDK](https://github.com/ossa-org/open-home-sdk).

## Licence

[MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), as you choose.
