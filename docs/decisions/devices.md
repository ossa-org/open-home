# Devices

## Context

A pocket computer with a small screen and keyboard, and later a phone app, have to reach the things of a home. Neither is a browser. Typing a password on a device with tiny keys is poor, and a session with all the rights of a person is too much for it. The certificate of the portal is made by itself, so a device cannot lean on a certificate authority. The portal knows no kind of device, so whatever fits one of them has to fit every client.

## Decision

A device has a key of its own and the home has one too. A person joins them by typing six symbols that the device shows. The protocol for who writes a client is [Devices](../devices.md).

| Part | How |
| --- | --- |
| Keys | ECDSA P-256. The device keeps the private half, in the Secure Enclave or StrongBox where there is one. The home makes its key at its first start, seals it with its secret, and keeps it in a collection that is in no archive. It is not the key of the certificate |
| Code | A short authentication string after a commitment, as in ZRTP and Bluetooth numeric comparison: the first 30 bits of a hash over both keys and both nonces, as six Crockford symbols. The device commits to its key and nonce before it sees the nonce of the home |
| Window | Adding is open for five minutes, for one person, and only while they ask. Without it the pairing requests get `403`. It closes when a device was added |
| Tickets | At most 16 tickets are given in any 300 seconds, counted for all people by a clock that does not jump. Opening or closing a window never resets the count, so no more than 16 tickets are live at once. Somebody in the middle has 16 tries for each 2^30, and cannot search offline |
| Approval | The person types the code in the portal they already use, with their password, and chooses `view` or `control`. Wrong codes are counted. At most 20 devices a person |
| Session | The device signs a pass of the home with its key. It gets a token for an hour, kept as a digest in memory, one for each device |
| Rights | Every request reads token, device, person and role again. The role of the person, each grant lowered to the level of the device, and never `manage` |
| Routes | A token works for `GET /api/things`, `GET /api/changes`, `POST /api/act`, `POST /api/words` and `GET` and `DELETE /api/device`. Everything else takes a browser session and refuses a device. A request with an `Authorization` header never falls back to a cookie |
| Ending | Removed under You. `end_sessions` removes the devices of the person, so each way of signing out everywhere does it. 90 days without a session end a device. The time of use only moves forward. An import of an archive removes all of them, before it writes and again after it was read back |
| Connections | A client checks the leaf of the connection against the list of leaves that the home signs, before a secret goes over it |

`POST /api/words` is a route of devices because a small client cannot read the files of translations. It answers a few texts from a language that is a plain tag, for the plugins that the caller may see. The path read from a plugin is built by the home from that tag alone, never from the caller.

Devices are in their own collection, which is not in an archive: a restore must not bring back a device that was removed, and a key means nothing in another home. The home does not trust a clock of a device, which may have none: nonces give freshness.

## Rejected

- **A QR code or a link that opens the portal.** Somebody else can make such a link, and it teaches people to type a password into a page that a device chose.
- **A short code without a commitment.** 30 bits can be searched in minutes.
- **Password sign-in on the device.** The puzzle takes 8 MiB, the person types on tiny keys, and the session has all rights.
- **A long bearer token given at pairing.** It can be copied, never changes, and does not use the secure hardware of phones.
- **The device flow of RFC 8628.** It trusts the certificate, which is made by itself here.
- **Pinning the certificate.** It breaks at each renewal. The list of leaves that the home signs follows the renewal.
- **Client certificates.** Proxies end TLS, and browsers and the one port get in the way.

## Consequences

- Strangers in the network can fill the 16 tickets while somebody has Add device open. The person tries again after a few minutes.
- A member of the home can use up the tickets, by opening and closing the window, and so delay the others for five minutes.
- Whoever persuades a person to type a code into their own portal, with their password, gets in, as with every device flow. The start at `view`, the password and the list under You limit it.
- A stolen device works until it is removed. The protocol asks firmware for encrypted flash, a key made while the radio gives entropy, deterministic signatures and a PIN.
- A proxy with a private CA needs that CA in the client.
- A password change, the second step and a reset of protection remove the devices of a person.
- A home that loses its secret makes a new key, and every device has to be paired again.
