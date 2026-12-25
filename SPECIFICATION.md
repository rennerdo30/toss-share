# Toss specification

Describes protocol version 2. Version 1 never worked between two devices and is
not supported.

## 1. Components

```mermaid
graph LR
  subgraph Device
    UI[Flutter app] <--> Bridge[flutter_app/rust] <--> Core[rust_core]
  end
  Core <-->|TCP + Noise| Peer[Paired device]
  Core <-->|WebSocket + Noise| Relay[relay_server]
  Relay <--> Peer
```

| Crate | Purpose |
|-------|---------|
| `rust_core` | The sync engine: identity, pairing, sessions, clipboard, storage |
| `relay_protocol` | Message types shared by the client and the relay |
| `relay_server` | Forwards ciphertext between devices |
| `flutter_app/rust` | Exposes the engine to Dart |

## 2. Identity

A device has one random 32-byte master key. HKDF-SHA256 derives from it, each
with its own label:

| Key | Use |
|-----|-----|
| Ed25519 signing key | Authentication at the relay |
| X25519 key | Noise static key |
| XChaCha20-Poly1305 key | Encryption of local data |

The **device ID** is `SHA-256("toss device id v2" || signing key || noise key)`
over the public keys. It cannot be claimed without the private keys.

The master key is kept in the macOS Keychain, the Windows Credential Manager or
the Linux Secret Service. On Android and iOS the app keeps it in the Android
Keystore or iOS Keychain. If the key cannot be read, Toss reports an error. It
never replaces it, because that would orphan all paired devices.

## 3. Links

All protocols run over a *link*: an ordered, lossless stream of frames of up to
65535 bytes in both directions.

**Local network.** TCP on a random port. Each frame has a big-endian `u16`
length prefix. The first frame says what the connection is for: `01` for a
session, or `02` followed by the room name for pairing.

**Relay.** Each frame is one relayed payload, prefixed with a random 8-byte
stream ID chosen by the side that opens the link. A new stream ID replaces the
previous link to that peer.

### 3.1 Discovery

Devices announce `_toss._tcp.local.` through mDNS with these TXT records:

| Key | Value |
|-----|-------|
| `v` | `2` |
| `id` | First 16 hex digits of the device ID |
| `room` | Name of the pairing room, only while pairing |

The device name is not announced. The ID prefix is constant, so an observer on
the same network can recognize a device again.

## 4. Pairing

A code has 8 characters from an alphabet of 32, without `0`, `O`, `1` and `I`.
The first 4 name the *room*, where the devices meet, and are public. The last 4
(20 bits) are the password.

```mermaid
sequenceDiagram
  participant J as Joining device
  participant H as Device showing the code
  J->>H: SPAKE2 message A
  H->>J: SPAKE2 message B
  Note over J,H: psk = HKDF(shared key)
  J->>H: Noise XXpsk0, message 1
  H->>J: message 2 with introduction
  J->>H: message 3 with introduction
  H->>J: "paired" (encrypted)
```

- Noise pattern: `Noise_XXpsk0_25519_ChaChaPoly_BLAKE2s`, prologue `toss pairing v2`.
- An introduction holds the signing key, device name, platform and relay address.
- If message 1 does not decrypt, the code was wrong. The host answers with an
  empty frame and counts the attempt. After 3 attempts, or 5 minutes, the code
  is void.
- The joining device stores the other one only after the final confirmation.

The joining device searches the local network first, then the relay. A QR code
holds `toss://pair?code=…` with optional `relay` and `addr` hints. Without a
relay of its own, a device adopts the one from the QR code or introduction.

## 5. Sessions

`Noise_IK_25519_ChaChaPoly_BLAKE2s`, prologue `toss session v2`. The responder
answers only if the initiator's key belongs to a paired device. Each direction
counts nonces implicitly, so a replayed, reordered, missing or altered frame ends
the session. Both sides then send `Hello`. Until the peer's `Hello` arrives, a
session is not used and does not replace an existing one, because the first
handshake message can be replayed.

There is at most one session per peer and route. If both sides connect at once,
the session opened by the device with the smaller ID is kept. The local network
is preferred for sending.

Records are encoded with postcard:

| Record | Meaning |
|--------|---------|
| `Hello` | Device name and platform, also sent after a rename |
| `ItemStart` | Item ID and encoded length |
| `ItemChunk` | Next part of the item |
| `ItemReceived` | The item arrived completely |
| `Ping`, `Pong` | Sent every 10 s. 30 s of silence ends the session |
| `Unpair` | The sender removed this device |

### 5.1 Items

An item is text, HTML with plain text, a PNG image, or files. The newest item for
each peer stays pending until `ItemReceived`, for up to 10 minutes, and is sent
again on the next session. Receivers ignore item IDs they have already seen, as
well as items above their size limit (25 MB by default, 100 MB at most).

Names of received files are reduced to one safe path component. Existing files
are never overwritten. Files go to `Downloads/Toss`.

## 6. Relay

The endpoint is `/v2/ws`, with postcard messages in binary WebSocket messages.
`/health` answers `ok`.

1. The relay sends `Challenge` with a random nonce.
2. The client answers with both public keys and an Ed25519 signature over
   `"toss relay auth v2" || nonce || noise key`. The relay computes the device ID.
3. The client sends `Watch` with the IDs of its paired devices.

Presence and traffic pass only between two devices that **watch each other**. To
anyone else a device is invisible and unreachable. A room has one owner and one
guest at a time.

The relay keeps its state in memory and stores nothing. It enforces limits on
connections per address, authentication time, message size, bandwidth, and
attempts to join rooms. A sender waits when a receiver is slow, so buffers stay
bounded.

Clients accept `ws://` only for local addresses and require `wss://` otherwise.

## 7. Storage

SQLite, with every value sealed by XChaCha20-Poly1305 with a random nonce. The
table, row and column are authenticated, so values cannot be moved or added from
outside. Row IDs, row counts and sizes are visible. Deleted data is overwritten
(`secure_delete`). Content above 10 MB is not kept in history.

Clipboard contents are never logged.

## 8. Clipboard

| Platform | Change detection | Confidential marker |
|----------|------------------|---------------------|
| macOS | `changeCount` | `org.nspasteboard.ConcealedType`, `TransientType` |
| Windows | Clipboard sequence number | `ExcludeClipboardContentFromMonitorProcessing` |
| Linux | Comparing content | Not available |
| Android, iOS | None: the user sends explicitly | Not needed |
