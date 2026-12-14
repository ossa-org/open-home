# Sign-in

## Context

A portal opens doors and moves robots, and some people will put it on the internet. It has no account elsewhere that could vouch for a person, no mail server for a forgotten password, and often runs on a small machine at home that has no domain name.

## Decision

The portal protects accounts by itself.

| Part | How |
| --- | --- |
| Password | Argon2id with 64 MiB and three passes, two at a time so that strangers cannot fill the memory. A new one has at least 10 characters and is judged by zxcvbn. An older hash is renewed at the next sign-in |
| Puzzle | ALTCHA with Argon2id, solved by WebAssembly in the browser, good for one try. It gets harder while tries fail |
| Tries | Five, and then a wait that doubles up to 15 minutes. A try counts before it is checked. A device somebody signed in on has a count of its own, so strangers cannot lock a person out |
| Second step | Codes after RFC 6238, each good once. Ten recovery codes, kept as hashes |
| Passkeys | WebAuthn with a check of the person on the device, which stands for both steps. They need a domain name and a certificate the browser trusts. The password stays a way in, so only codes count as protection for it |
| Session | A random token kept as a hash, in a cookie that scripts cannot read, that is bound to the host and goes over HTTPS only |
| First account | Only in the first hour after a start |

The secret of the codes is sealed with the key of the home. The second step and the passkeys are not in an archive: a passkey belongs to an address, and a file that carries a second factor makes it a first one.

## Rejected

- **A puzzle service such as reCAPTCHA or Turnstile.** It sends every sign-in to somebody else.
- **Codes by mail or SMS.** They need an account with a sender.
- **Locking an account after wrong tries.** Anybody who knows a name could keep its owner out.
- **A secret pepper in the hashes.** An archive with people would not open in another home.
- **Strict-Transport-Security from the portal.** It counts for every port of the host and would break other programs there. The proxy can set it.

## Consequences

- Who can run a program on the machine can get into every account, with `open-home recover`. That is also the way back when everything is lost.
- After a restore in a new home people sign in with the password and set up the second step again.
