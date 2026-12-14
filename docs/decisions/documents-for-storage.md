# Documents for storage

## Context

A plugin keeps its data in the portal's database. SQLite and Postgres come first and others have to fit in. An export of a standalone app has to open in its plugin, and the other way round. That exchange matters most.

## Decision

An app stores JSON documents in named collections through one port, `Documents`: `get`, `put`, `delete`, `list` by prefix, and a batch that happens completely or not at all. Standalone, the port is a SQLite file. In the portal it goes over the bus, and the portal writes to the database chosen for the plugin.

An archive is all documents of an app with a header: the format, the app, the schema version and the time. One piece of code writes and reads it for every app and both hosts.

```mermaid
flowchart LR
  app[Standalone app] -- export --> file[Archive]
  file -- import --> plugin[Plugin in Open Home]
  plugin -- export or scheduled backup --> file
  file -- import --> app
```

- An import adds and updates. It deletes nothing, and it happens completely or not at all.
- An older archive is upgraded by the same steps as an older database. A newer one is refused, with the version that is needed.
- An archive holds passwords of devices. Later it can be locked with a passphrase. Only an administrator can make or read one in the portal.

## Rejected

- **Giving the plugin an address of a SQL database.** Every plugin would carry every driver, hold the credentials and write its own backup. A new database would mean a new release of each plugin.
- **Copying the database itself.** A dump of Postgres does not open in SQLite.

## Consequences

- The portal can back up a plugin that crashed, and can move its data to another database without its help.
- There are no joins. An app with large series of measurements will need another port, which is added when the first one does.
- open-robot moves from its tables to documents once. Its old file stays as it was, and its old TOML export can still be imported.
- Two copies of an app can now hold the same robot, which takes one connection. After an import the app says that the other copy has to let go.
