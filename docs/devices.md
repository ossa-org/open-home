# Devices

How a client that is not a browser gets into Open Home, and what it may do. A pocket computer, a phone app or a wall panel all use the same requests. This page is all a client needs. The reasons are in [Devices](decisions/devices.md).

## Rules for every request

- Every body is JSON, and every answer is JSON, except where it says `204`. A refusal is `{"code": "refused", "message": "..."}`. The `message` is for people, and the `code` and the status are for programs.
- A body has 4 KB at most. A larger one gets `413`.
- Binary values are lower-case hex, with no `0x` and no spaces. Upper case is refused.
- A key is a compressed SEC1 point of P-256: 33 bytes, so 66 digits, the first byte `02` or `03`. A signature is ECDSA P-256 with SHA-256, as `r` and `s` of 32 bytes each, big-endian, joined: 64 bytes, so 128 digits. A nonce is 32 random bytes, so 64 digits. A SHA-256 is 32 bytes.
- A text that is hashed or signed is ASCII, its parts separated by one line feed (`\n`), with none at the end. `sha256(x)` means the SHA-256 of the bytes of the text `x`, written as hex. The ticket and the pass are texts: hash them as they came, as the characters of the hex.
- The home does not use a clock for a device. A device needs no clock either: freshness comes from nonces.
- Address the portal on its one HTTPS port. See [Connections](#connections) before anything secret goes over a connection.

## Keys

The home has a signing key of its own, made at its first start. `home` in every answer is its public key. It is not the key of the certificate, so it stays when the certificate changes. A home that cannot read its key makes a new one and removes all devices, so every device finds itself unpaired.

The device makes its own key and keeps the private half. The home never sees it. Nothing secret is ever sent.

## Pairing

A person opens the portal they already use, goes to You, Devices, presses Add device, and so opens a window of 5 minutes. A device shows its code only after it got an answer from the home, and the person types it. Nothing else joins a device to a person, and the portal never shows a code.

### 1. `POST /api/device/pair`

Body: `{"commitment": "<hex 32>"}` with

```
commitment = sha256("open-home commit 1" \n key \n nonceD)
```

`key` is the public key of the device and `nonceD` a fresh nonce. The device chooses both before it sees anything from the home.

Every request of step 1 gets a new `nonceD`, whatever ended the attempt before it: a refusal, a lost connection or a time limit. Step 2 sends `nonceD` in the clear. A device that commits to the same one again lets somebody in the middle, who has seen it, search for a `nonceH` that makes the device show the code of the real home for a wrong key.

Answer `200`:

```json
{ "home": "<hex 33>", "certificates": "<hex 32>,<hex 32>", "nonce": "<hex 32>", "ticket": "<text>", "signature": "<hex 64>" }
```

`nonce` is `nonceH`, from the home. `ticket` is a sealed pass, good once and for 5 minutes. `signature` is by the home over

```
"open-home pair 1" \n commitment \n nonceH \n certificates \n sha256(ticket)
```

where `certificates` is the text of the answer. The device checks the signature with `home`, and checks the certificate of the connection, see [Connections](#connections). On a first contact it does not know the home yet, so it can only check the signature against `home` itself. That is safe: the code in step 3 covers the key of the home.

Refused: `403 nobody is adding a device` while no window is open, and `403 too many devices ask, try again later` when 16 tickets were given in the last 300 seconds, whatever the windows did in that time. `422` for a commitment that is not 32 bytes of hex.

### 2. `PUT /api/device/pair`

Body: `{"ticket": "<text>", "key": "<hex 33>", "nonce": "<hex 32>", "name": "<text>", "signature": "<hex 64>"}`. `nonce` is `nonceD`, the one in the commitment. `signature` is by the device over

```
"open-home join 1" \n home \n sha256(ticket) \n sha256(name)
```

`name` is how people will know the device: 1 to 40 characters, without spaces at either end, and without control characters or characters that only steer a text, such as U+202E. It is signed as it is sent, so send it trimmed.

Answer `204`. The home keeps the request in memory, at most 16, until the last window closes.

Refused: `403 nobody is adding a device`, `403 this took too long, start again` for a ticket that is old or was used already, `403 this device cannot be added` when the commitment does not fit the key and the nonce, when the signature is wrong or when the key is paired already or waits already, `422` for a field that is not what it should be and for a bad name: one that is empty, longer than 40 characters, or has a control, format, line separator or invisible filler character. Any request that reached the ticket uses it up, so start again from step 1.

### 3. The code

Both sides compute it. The home does it to find the request, the device to show it.

```
hash = sha256("open-home code 1" \n key \n home \n nonceD \n nonceH)
bits = the first 30 bits of hash: the first four bytes as a big-endian number, shifted right by 2
```

The code is 6 symbols of Crockford base32, five bits each, the highest bits first, from the alphabet `0123456789ABCDEFGHJKMNPQRSTVWXYZ`. The device shows it in two groups, `7K4 M2P`. It must show the code only when the signature of step 1 fit.

### 4. The person types it

The person types the six symbols in the portal, with their password, and chooses `view` or `control`, which starts at `view`. Case, spaces and dashes do not matter, `O` is `0`, and `I` and `L` are `1`. The home looks for a waiting request with that code, and wants exactly one. Wrong codes and wrong passwords are counted and slow down. A person has 20 devices at most. The window closes when a device is added.

Why a person who types the code cannot be fooled by somebody in the middle: the device committed to its key before it saw `nonceH`, the home signed `nonceH`, and the code covers both keys and both nonces. A relay that shows the device its own home key makes a code that the real home never computes. Only 16 answers of step 1 are given in any 300 seconds, so a relay has 16 tries for each 2^30.

## Getting in

The device does this at every start and when its token ended. It asks every 2 seconds while it shows a code, until it is paired.

### 1. `POST /api/device/hello`

Body: `{"nonce": "<hex 32>"}`. Anyone may ask. Answer `200`:

```json
{ "home": "<hex 33>", "certificates": "<hex 32>,...", "pass": "<text>", "signature": "<hex 64>" }
```

`pass` is good once, for 60 seconds. `signature` is by the home over

```
"open-home hello 1" \n nonce \n certificates \n sha256(pass)
```

A paired device goes on only if `home` is the key it was paired with. It checks the signature first, since anybody in the network can answer with some key. For another key it sends nothing more on that connection and tells its person that this is not the home it knows. It keeps its keys and goes on looking for its home, so that a wrong answer cannot stop it for good.

### 2. `POST /api/device/session`

Body: `{"key": "<hex 33>", "pass": "<text>", "signature": "<hex 64>"}`, the signature by the device over

```
"open-home session 1" \n home \n sha256(pass)
```

Answer `200`:

```json
{ "token": "<hex 32>", "seconds": 3600, "name": "Pocket", "person": "Ala", "language": "pl", "degrees": "celsius" }
```

`language` and `degrees` are what the person chose, or `null`. The token is good for `seconds`. A device has one token: a new session replaces the one before. A device that waits for its code keeps the pass and asks again every 2 seconds with the same one, until it gets something else than `403 not paired`, or `403 this took too long, start again` after 60 seconds, and then it asks for a new hello.

Refused: `403 not paired` for a key that is unknown, before any signature is checked, and for a signature that is wrong, `403 this took too long, start again` for a pass that is old or was used, `422` for a malformed field.

## What a device may do

Send `Authorization: Bearer <token>`. It is accepted on exactly these requests:

| Request | What |
| --- | --- |
| `GET /api/things` | The things it may see, as for a person |
| `GET /api/changes` | A stream of server-sent events: `things` with all of them first, then `thing` for each that changes and `gone` for each that leaves |
| `POST /api/act` | An action, with the same body as the interface sends |
| `POST /api/words` | The names of a few texts in a language, see [Words](#words) |
| `GET /api/device` | Who this device is: `id`, `name`, `person`, `level`, `language`, `degrees` |
| `DELETE /api/device` | Leaves: the home forgets the device. `204` |

Everything else needs a browser and refuses a device with `401`. A request with an `Authorization` header is a device or nobody: a wrong header gets `401` even beside a good cookie.

Each request reads the token, the device, the person and the role again. What a device may do is what the role of its person gives, each grant lowered to at most the level of the device, and never `manage`. A change of the role counts at once. In the audit and at plugins the device is `Ala · Pocket`. The audit of an added device names the device and its level, never a code, a key or a token.

A `401` means the token ended or the device was removed: do a hello and a session. `403 not paired` there means the person removed the device. The stream ends at once when the device is removed, and within 15 seconds when the token ran out, so a client that reads it to its end has to ask again: do a hello and a session, and `403 not paired` says that it was removed.

A person removes devices under You. A device ends when its person signs out everywhere: a new password, the second step switched on, protection reset, or the person removed. It also ends after 90 days without a session, and when an archive is imported.

## Words

Plugins write the titles of their things in English, and bring the translations as files. A client with little memory cannot read whole files, so it asks for the few texts it shows.

`POST /api/words`, body (a device has 4 KB, a person 64 KB; more gets `413`):

```json
{ "language": "pl", "words": { "lamps": ["Lamp", "Bulb"] } }
```

`language` is two or three small ASCII letters, such as `pl`. Anything else, such as `pl-PL`, a capital or a path, gets `422`. The keys of `words` are ids of plugins, and the values the English texts.

Answer `200`:

```json
{ "lamps": { "Lamp": "Lampa" } }
```

Only texts that have a translation are in it, and a plugin without one is left out. That is also what a plugin gets when the caller may not see it, when it is switched off, when it does not answer in 5 seconds, or when its file is not a JSON object or is larger than 1 MB. A text that is not in the answer is shown as it is. `en` needs no file and always gets `{}`. The home reads `languages/<language>.json` from the view of the plugin, as the browser does, and keeps what it read in memory, 8 MB at most for all plugins together, only while the plugin runs on from the same start: a switch, an update, a rollback, a new install or a removal gives fresh words. Requests at the same time for one file read it once, and a plugin that did not answer is not asked again for 30 seconds. A request from another site with a cookie is refused, as for every change.

## Connections

This is a duty of every client. The certificate of the portal is made by itself and changes with new keys about once a year, or when an administrator asks. It is no secret, but a client must know that a connection goes to the home that it paired with.

- Before a token, a ticket or a session request goes over a TLS connection, check the leaf certificate of that very connection: the SHA-256 of its DER is in the last `certificates` list that the paired home signed, or the leaf chains to a root that the client trusts for the name it dials, as with a portal behind a proxy.
- A leaf that is not known means a new hello on that connection first, and nothing else before the signature of that hello fits.
- If the list of that hello does not hold the leaf either, close the connection and connect again. After a renewal an old connection still shows the old leaf. An older list never vouches for a connection.
- The portal speaks TLS 1.3 only.
- A client may not turn off the check of the chain and trust everything. It may compare a hash instead of a chain.

## Advice for firmware

- Turn on flash encryption and NVS encryption, and keep the private key in encrypted NVS. Release mode of the eFuses is irreversible, so decide it on purpose.
- Make the key only while the radio gives entropy, or between `bootloader_random_enable()` and `bootloader_random_disable()`. Never at the first moment of the first boot.
- Use deterministic ECDSA (RFC 6979, `MBEDTLS_ECDSA_DETERMINISTIC`) for every signature. The vectors below can then be reproduced exactly.
- Offer a PIN on the device before `control` actions. A stolen device works until its person removes it.
- Keep the home key that was paired. A new home key means a new home, so the device forgets it only on purpose, for example with a key combination.
- The 512 KB of an ESP32-S3 are enough for one TLS connection. Close the stream and the request connection in turns if memory is short.

## Advice for phones

- Make the key in the Secure Enclave (iOS) or in StrongBox or the Keystore (Android), as an ECDSA P-256 key that cannot leave. Sign with SHA-256.
- Both systems give a signature as DER. Convert it to `r || s` of 32 bytes each, left-padded with zeros.
- The system gives the public point uncompressed (65 bytes, `04` first). Send it compressed: `02` or `03` by the parity of `y`, then `x`.
- Show the six symbols in the app, as a device does. A link that carries a key is not the way to pair, because it can come from somebody else.

## Test vectors

Keys are the private scalars below, repeated to 32 bytes. Nonces are bytes repeated 32 times. All of them were made with deterministic ECDSA (RFC 6979), so a client with the same keys gets the same signatures.

| Input | Value |
| --- | --- |
| Device private key | `11` x 32 |
| Home private key | `22` x 32 |
| `nonceD` | `33` x 32 |
| `nonceH` | `44` x 32 |
| Hello nonce | `55` x 32 |
| Ticket (a text) | `7469636b6574` |
| Pass (a text) | `70617373` |
| Name | `Pocket` |
| Certificates (a text) | `aa11,bb22` |

```
device key: 020217e617f0b6443928278f96999e69a23a4f2c152bdf6d6cdf66e5b80282d4ed
home key: 03d65a93977caa3d1b081852ff57a79e465f1660577304baead505dd3a48589cf3
commitment: d2e1763977ef1b5cc5a093a03510e31f30d77e32c397773c07800af91891052e
code: TSNYRX
ticket digest: d6049fb22b8cd063eba3373923b3bf98afc29103cf593a866e44a4578d8f1eaf
name digest: c13c5a5f8381d294e340df65150efcb14655fd4038395488d184b96e9ce333da
pair signature: cde513fd5093c4c994b3650422250e94db402e814b2a99ab9fc1426067dfd8697c46ce25b978a78148594e179bb36a01e6e65e6b669822bc551af7a8d0123c1e
join signature: 4bcbc7fb1ceb233d3486c3e929254e784ff4f6228a323251d3cfb00589281c09d7b66cac42b08e7b35431c97adc4cee8cc2ab4d5f536f89e1c409574f8d67172
hello signature: e97ae1b4083da0f2dbf036f1a9ca43f499ae1eeb375d1ba70252d4b3fc16f2dc61e599cde44e44e076fd9eaad8707eec9d7862acb53704204d246addc9075580
session signature: a04597ebdd2a20714c8fd6d171c92f0442bdf4fdd7713a4b5b990b290e642155f1a8a0c7ed22dd8ca3d8ba3763e30fb513a60c0e07fe0c9f0b865b0fc0935ba2
```

The `ticket digest` is the SHA-256 of the 12 characters `7469636b6574`. The `name digest` is the SHA-256 of the 6 bytes `Pocket`. The `pair signature` is by the home over the text of step 1 of pairing with these values, the `join signature` by the device over step 2, the `hello signature` by the home over the hello text, and the `session signature` by the device over the session text. A test in `crates/app/src/pairing.rs` computes all of these and checks that they are the ones on this page.
