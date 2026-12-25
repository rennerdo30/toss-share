# Changelog

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

Toss was rebuilt. The previous version could not connect two devices.

### Added
- Pairing with a short code or QR code, locally and through a relay
- Automatic connection over the local network or a relay, with reconnection
- Encrypted history with search
- Files can be dropped on the window to send them
- Confidential clipboard items stay on the device (macOS, Windows)

### Changed
- New protocol based on SPAKE2 and Noise
- The device identity is kept in the system key store
- The relay stores nothing, needs no configuration and authenticates devices by key
- New user interface

### Removed
- Teams, the relay's admin dashboard and database, STUN/TURN and the browser
  extension
- The built-in updater, which installed downloads without verifying them
- Data and pairings from earlier versions are not migrated
