<img src="docs/public/logo.svg" alt="" width="96">

# Toss

> Copy on one device, paste on another.

[![CI](https://github.com/rennerdo30/toss-share/actions/workflows/ci.yml/badge.svg)](https://github.com/rennerdo30/toss-share/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](https://opensource.org/licenses/MIT)

Toss shares the clipboard between your own devices: text, formatted text, images
and files. Devices talk to each other directly on the local network. For devices
on different networks you can run a small relay. Everything is end-to-end
encrypted, and there are no accounts.

## Platforms

| Platform | Sending | Receiving |
|----------|---------|-----------|
| macOS, Windows, Linux | Automatic, from the tray | Automatic |
| Android, iOS | Tap **Send clipboard** while Toss is open | Text is copied while Toss is open. Images and files go through the share sheet |

Phones do not let apps use the clipboard in the background, so Toss does not
pretend to sync there. iOS also restricts local discovery: pair by scanning the
QR code, and use a relay for reliable syncing.

## Install

There is no stable release yet. The
[nightly pre-release](https://github.com/rennerdo30/toss-share/releases/tag/nightly)
is built from `main`. Builds are not signed by a known publisher, so macOS and
Windows show a warning. The iOS build needs your own signing.

To build it yourself you need [Rust](https://rustup.rs) 1.89+ and
[Flutter](https://docs.flutter.dev/get-started/install) 3.50+:

```bash
git clone https://github.com/rennerdo30/toss-share.git
cd toss-share
make run
```

## Pair two devices

1. On one device choose **Add device**. It shows a QR code and a code like `K7QF-3M9X`.
2. On the other device choose **Add device**, then **Enter code**, and type or scan it.

A code works once, for five minutes, and for at most three wrong attempts.

## Relay

A relay connects devices that are not on the same network. It keeps nothing on
disk, needs no account, and cannot read what it forwards. With a domain that
points to your server:

```bash
cd relay_server
TOSS_DOMAIN=relay.example.com docker compose up -d
```

Then enter `wss://relay.example.com` under **Settings → Relay** on one device.
Devices you pair afterwards pick it up on their own. See
[the relay guide](docs/src/content/docs/relay.mdx) for all options.

## Security

- Pairing uses SPAKE2, so nobody in between, relay included, can test guesses
  of a code offline.
- Every connection is a Noise IK session with fresh keys. There is no
  unencrypted fallback.
- History and paired devices are stored encrypted. The key is kept in the
  Keychain, Credential Manager, Secret Service or Android Keystore.
- Items that password managers mark as confidential are not sent. This works on
  macOS and Windows; Linux offers no reliable way to detect it.

[SPECIFICATION.md](SPECIFICATION.md) describes the protocol and
[SECURITY.md](SECURITY.md) what Toss does and does not protect against. The code
has not had an independent security audit.

## Development

```bash
make help   # all commands
make ci     # everything CI checks
```

See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

[MIT](LICENSE). The bundled Open Sans font is under the
[SIL Open Font License](flutter_app/assets/fonts/OFL.txt).
