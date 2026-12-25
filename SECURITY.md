# Security policy

## Reporting a vulnerability

Please do not open a public issue. Use
[private vulnerability reporting](https://github.com/rennerdo30/toss-share/security/advisories/new)
on GitHub. Include the affected version, the steps to reproduce, and the impact.

Only the latest build from `main` is supported until there is a stable release.

## What Toss protects against

| Attacker | Protection |
|----------|------------|
| Someone on your network | All traffic is encrypted and authenticated. Unknown devices get no reply |
| A malicious relay | Sees device IDs, addresses, timing and sizes, but no content. Cannot join a pairing without guessing the code |
| Someone guessing a pairing code | 3 attempts out of about a million possibilities, within 5 minutes |
| Someone who copies the database | Contents are encrypted with a key from the system key store |
| Someone who steals a key later | Recorded sessions stay secret, because every session uses fresh keys |

## What it does not protect against

- **Malware on a paired device.** It can read the clipboard anyway.
- **A paired device you no longer trust.** It receives everything you copy. Remove
  it under *Devices*.
- **Unmarked secrets.** Passwords copied from an app that does not mark them as
  confidential are sent like any other text. On Linux this applies to all apps.
- **Recognition on a local network.** Discovery uses a constant identifier.

## Cryptography

Toss uses Noise ([snow](https://crates.io/crates/snow)), SPAKE2
([spake2](https://crates.io/crates/spake2)), Ed25519, X25519, HKDF-SHA256 and
(X)ChaCha20-Poly1305. The authors of the `spake2` crate note that it has not been
independently audited, and neither has Toss.
