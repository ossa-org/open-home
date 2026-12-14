# Plugins as processes

## Context

A plugin is somebody else's code with access to a home. It needs sockets of its own, for example MQTT over TLS to a robot, and it may be written in any language.

## Decision

A plugin is a process inside the portal's container. It has its own system user, its own folder and one socket to the bus. Its view is served under an address made for one session, in a frame with an opaque origin. Packages are built in advance and come from the releases of a repository.

## Rejected

- **A container for each plugin.** The isolation is better, but the portal would need the Docker socket, which is control over the whole machine.
- **WebAssembly.** The isolation is better as well, but the TLS and radio libraries these devices need do not run there well enough today.
- **A library loaded into the portal.** One crash takes everything down, and there is no isolation.
- **Building from source when installing.** The image would carry a Rust and a Node toolchain, and an install would take many minutes.

## Consequences

- A repository can be installed only once it has a release with a package for the system.
- Plugins cannot read each other's files or the portal's, but they share its network. An administrator still has to trust what they install, and the portal says so.
- The view has no `localStorage`. Settings of a view go to documents.
- Finding devices by broadcast needs the network of the host. Docker on macOS and Windows does not pass it on, so every app also takes an address by hand.
