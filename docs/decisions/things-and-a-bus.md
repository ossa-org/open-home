# Things and a bus

## Context

The first plugin is a robot and the next is lighting. What comes after is unknown. Devices differ in protocol, in what they can do, and in whether they push their state or have to be asked.

## Decision

A plugin publishes things that describe their own properties, actions and events with JSON Schema. All parts talk over one bus inside the portal. A shared vocabulary is optional.

## Rejected

- **A fixed class for each kind of device**, as [Home Assistant](https://developers.home-assistant.io/docs/core/entity/light) has for lights, vacuums and more. It gives rich controls, but a new kind of device waits for a change in the core.
- **MQTT as the inside bus.** It knows topics, not things or answers. Schemas, requests and access would be built on top, and a broker would have to ship in the container. An MQTT plugin can still connect devices that speak it.
- **HTTP from the portal to each plugin.** Every pair of plugins would need its own way to talk, and state would be polled.

## Consequences

- The portal can show a device it has never heard of, but a plain control is all an unknown one gets.
- Two plugins work together only where they use the same words, so the vocabulary needs care.
- The bus is the one place where everything passes. A fault in it stops all plugins, so it stays small and is tested hardest.
