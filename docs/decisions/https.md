# HTTPS

## Context

A portal at home has no domain name at first, and often gets a reverse proxy later. Passwords and sessions pass through the network in both cases. Somebody can also record a connection today and open it when there are quantum computers. Nobody can buy a certificate yet that such a computer could not forge, and no browser would take one.

## Decision

The portal speaks HTTPS from the first start, on one port, with certificates it makes itself.

| Part | How |
| --- | --- |
| Certificates | Two, for a year: ML-DSA-65 and ECDSA P-256. The handshake takes the first one the other side understands |
| Keys of a connection | X25519MLKEM768 first, then X25519. TLS 1.3 alone |
| Version of HTTP | HTTP/2, and HTTP/1.1 for who knows no other. Each widget keeps a connection for its changes, and over HTTP/1.1 a browser opens six at most |
| Renewal | By itself two months before the end, with new keys, or at once when an administrator asks |
| A certificate of one's own | Taken from a file in the settings. It is checked, replaces both, and is never renewed by the portal |
| Where the keys are | Sealed in the documents of the portal, in no archive |
| Plain HTTP | Comes to the same port, is told by its first byte and sent to HTTPS. Only a proxy that says `X-Forwarded-Proto: https`, and the check of health, get an answer |

## Rejected

- **Certificates from an ACME service.** It needs a domain name, a port that is open to the internet and a service outside, and it publishes the name of the home.
- **A proxy inside the container.** It is one more program to keep up to date, for what the server does in a few lines.
- **HTTP/3.** Chrome [refuses it](https://groups.google.com/a/chromium.org/g/proto-quic/c/aoyy_Y2ecrI/m/R-Mdl9noBAAJ) with a certificate of one's own root, even a trusted one, and the [library for Rust](https://github.com/hyperium/h3) calls itself experimental. A proxy with a public certificate can offer it without a change here.
- **A second port for plain HTTP.** It has to be opened, explained and guarded.

## Consequences

- A browser warns about the certificate until there is one it trusts. Passkeys do not work before that.
- A proxy that checks the certificate of the portal has to be told about each new one. A certificate of one's own avoids it.
- A proxy in front should speak HTTP/2 to the browser, or a dashboard with many widgets stops loading.
- When browsers take certificates with ML-DSA, one from a file works without a change here.
