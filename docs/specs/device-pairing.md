# Device pairing

A device or an app that is not a browser gets into Open Home with its own key, after a person typed the six symbols it shows into the portal. The first client is a pocket computer with an ESP32-S3, later mobile apps. The mechanism knows no kind of device.

## Requirements

- No password is typed on the device, and no secret is ever sent.
- Somebody in the middle of the pairing has 16 tries for each 2^30 in one opening, and cannot search offline.
- A person is asked once, in the portal they already use, with their password, and chooses `view` or `control`.
- A token is good for an hour, reaches only things, changes, act and the device itself, and never `manage`.
- Whatever signs a person out everywhere removes their devices. An archive carries none, and an import removes them.
- A client can be written from [Devices](../devices.md) alone, and checked against its test vectors.

## Behaviour

| Step | Who | What |
| --- | --- | --- |
| Window | A person, in a browser | `POST /api/devices/window` opens adding for five minutes. `DELETE` closes it |
| Commit | The device | `POST /api/device/pair` with a commitment. The home answers with its key, the leaves of its certificates, a nonce, a ticket and a signature |
| Join | The device | `PUT /api/device/pair` with its key, nonce, name and a signature. The home keeps it in memory |
| Approve | A person | `POST /api/devices` with the code, the level and the password |
| Hello | The device | `POST /api/device/hello` gives a pass of the home, signed |
| Session | The device | `POST /api/device/session` with a signature over the pass gives the token |
| Use | The device | `Authorization: Bearer` at `GET /api/things`, `GET /api/changes`, `POST /api/act`, `GET` and `DELETE /api/device` |
| Remove | A person or the device | `DELETE /api/devices/{device}` or `DELETE /api/device` |

## Limits

A body of `/api/device/*` has 4 KB at most. 16 tickets in any 300 seconds, 20 devices a person, 90 days without a session, a name of 1 to 40 characters without format characters, line separators or invisible fillers. A stream ends at once when its device is removed, and looks again every 15 seconds for a token that ran out.

## New messages

`nobody is adding a device`, `too many devices ask, try again later`, `not paired`, `this device cannot be added`, `a device can only view or control`, `a person can have 20 devices`, `there is no such device`, `this is not a commitment`, `this is not a key`, `this is not a nonce`, `this is not a signature`.

## Proof

Tests in `crates/app/src/device_tests.rs` and `pairing.rs`, and in `crates/server/tests/portal.rs`, play the whole way over HTTP, each refusal, the removal between a known key and a stored token, each way of signing out everywhere, the archive, the role that caps a device at once, and the audit without a secret.
