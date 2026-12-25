# Toss

Clipboard sharing between a user's own devices, end-to-end encrypted.

## Rules
- `make ci` must pass before a commit.
- Every behavior change needs a test. Sync behavior is tested end to end in
  `rust_core/tests/sync.rs`, not with mocks.
- Keep `SPECIFICATION.md`, `README.md` and `docs/` in step with the code.
- Commits follow [Conventional Commits](https://www.conventionalcommits.org).

## Layout
- `rust_core/`: sync engine. `engine.rs` is the entry point.
- `relay_protocol/`: messages shared by client and relay.
- `relay_server/`: stateless relay.
- `flutter_app/`: UI. `rust/` is a thin bridge, with no logic of its own.
- `docs/`: Starlight site. Diagrams use Mermaid.

## Security
- Never log clipboard contents, device names or full device IDs.
- Never add an unencrypted path, not even as a fallback.
- Treat everything from peers and the relay as hostile: bound sizes, clean
  names, reject what does not decode.
- Never replace a master key that could not be read.

## UI
- No text in widgets. Add it to `flutter_app/lib/src/l10n/app_en.arb` and run
  `make generate-l10n`.
- Icons come from `branding/*.svg` through `make generate-icons`.
- Check changes with `test/screenshots_test.dart` in light and dark.

## Commands
`make help` lists them. After changing `flutter_app/rust/src/api`, run
`make generate-ffi` and commit the generated files.
