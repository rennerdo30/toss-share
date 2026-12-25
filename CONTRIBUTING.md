# Contributing

Bug reports and pull requests are welcome. For larger changes, please open an
issue first. Report vulnerabilities as described in [SECURITY.md](SECURITY.md).

## Setup

You need Rust 1.89+ and Flutter 3.50+. `make setup` checks your machine.

- **macOS:** Xcode and CocoaPods
- **Windows:** Visual Studio with *Desktop development with C++*
- **Linux:** `clang cmake ninja-build pkg-config libgtk-3-dev libx11-dev libxi-dev liblzma-dev`

On macOS, start builds with `make` if the project is on an ExFAT drive. Such drives
cannot hold app bundles, so `make` links `flutter_app/build` to
`~/Library/Caches/toss-build`. After that, `flutter run` works directly too.

## Workflow

1. Branch from `main`.
2. Run `make ci`. It has to pass.
3. Use [Conventional Commits](https://www.conventionalcommits.org), such as
   `fix(core): keep the session when a peer is renamed`.
4. Update `SPECIFICATION.md` if the protocol or storage changes.

Generated files are committed. Regenerate them after a change:

| Changed | Run |
|---------|-----|
| `flutter_app/rust/src/api` | `make generate-ffi` |
| `flutter_app/lib/src/l10n/app_en.arb` | `make generate-l10n` |
| `branding/*.svg` | `make generate-icons` |

## Layout

| Path | Content |
|------|---------|
| `rust_core/src/engine.rs` | Start here: ties everything together |
| `rust_core/src/{noise,pairing,session}.rs` | Protocols, independent of the transport |
| `rust_core/src/{lan,relay}.rs` | The two transports |
| `rust_core/tests/sync.rs` | End-to-end tests with real engines and a real relay |
| `relay_server/tests` | Hostile clients against the relay |
| `flutter_app/lib/src/model.dart` | State shown by the UI |
| `flutter_app/lib/src/l10n/app_en.arb` | All texts |

To test two devices on one machine, use the tests in `rust_core/tests/sync.rs`.
Two tests need the real system and run only on request. The clipboard one puts
plain text back afterwards:

```bash
cargo test --test sync -- --ignored              # mDNS on the real network
cargo test --lib system_clipboard -- --ignored   # the system clipboard
```

To review the UI without a device:

```bash
cd flutter_app
flutter test test/screenshots_test.dart --dart-define=SCREENSHOTS=/some/directory
```
