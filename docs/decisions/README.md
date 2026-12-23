# Decisions

| Decision | In one line |
| --- | --- |
| [Things and a bus](things-and-a-bus.md) | Components describe themselves, and everything talks over one bus |
| [Plugins as processes](plugins-as-processes.md) | A plugin is a process with its own user, and its view is sandboxed |
| [Documents for storage](documents-for-storage.md) | Plugins store documents, and the portal alone knows the database |
| [Sign-in](sign-in.md) | Accounts stay in the portal, with a puzzle, a second step and passkeys |
| [HTTPS](https.md) | One port, certificates the portal makes, safe from a quantum computer where the other side can |
| [Devices](devices.md) | A device has a key of its own and joins by a code a person types |
| [One app, two hosts](one-app-two-hosts.md) | Each app is standalone and a plugin, with shared parts in an SDK |
