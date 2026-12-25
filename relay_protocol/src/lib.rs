//! Wire protocol shared by the Toss client and the relay server.
//!
//! Both sides compile against these exact types, so they cannot drift apart.
//! Messages are postcard-encoded and sent as binary WebSocket messages.

use std::fmt;
use std::str::FromStr;

use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};

/// WebSocket endpoint. The version is part of the path, so incompatible
/// clients get a clean 404 instead of undecodable messages.
pub const WS_PATH: &str = "/v2/ws";
pub const HEALTH_PATH: &str = "/health";

/// Largest payload one `Send` or `RoomSend` may carry. It fits one maximum
/// size Noise message (65535 bytes) plus the client's stream header.
pub const MAX_PAYLOAD: usize = 65_535 + 64;
/// Largest encoded message either side accepts.
pub const MAX_MESSAGE: usize = MAX_PAYLOAD + 256;
/// Most devices one client may watch.
pub const MAX_WATCHED: usize = 64;
/// Length of a pairing room name.
pub const ROOM_LEN: usize = 4;

const DEVICE_ID_CONTEXT: &[u8] = b"toss device id v2";
const AUTH_CONTEXT: &[u8] = b"toss relay auth v2";

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ProtocolError {
    #[error("malformed message")]
    Malformed,
    #[error("invalid device id")]
    InvalidDeviceId,
    #[error("authentication failed")]
    AuthenticationFailed,
}

/// Self-certifying device identifier: a hash over both public keys, so nobody
/// can claim an ID without holding the matching private keys.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct DeviceId([u8; 32]);

impl DeviceId {
    pub fn from_keys(signing_key: &[u8; 32], noise_key: &[u8; 32]) -> Self {
        let mut hasher = Sha256::new();
        hasher.update(DEVICE_ID_CONTEXT);
        hasher.update(signing_key);
        hasher.update(noise_key);
        Self(hasher.finalize().into())
    }

    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

impl fmt::Display for DeviceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&hex::encode(self.0))
    }
}

/// Debug output is shortened: full IDs do not belong in logs.
impl fmt::Debug for DeviceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}…", hex::encode(&self.0[..4]))
    }
}

impl FromStr for DeviceId {
    type Err = ProtocolError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let mut bytes = [0u8; 32];
        hex::decode_to_slice(value, &mut bytes).map_err(|_| ProtocolError::InvalidDeviceId)?;
        Ok(Self(bytes))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClientMessage {
    /// Answers [`ServerMessage::Challenge`].
    Authenticate {
        signing_key: [u8; 32],
        noise_key: [u8; 32],
        signature: Vec<u8>,
    },
    /// Replaces the set of devices this client is willing to talk to. Traffic
    /// and presence flow only between devices that watch each other.
    Watch {
        peers: Vec<DeviceId>,
    },
    Send {
        to: DeviceId,
        payload: Vec<u8>,
    },
    /// Opens a pairing room as its owner.
    OpenRoom {
        room: String,
    },
    /// Joins a pairing room somebody else opened.
    JoinRoom {
        room: String,
    },
    LeaveRoom,
    RoomSend {
        payload: Vec<u8>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServerMessage {
    Challenge {
        nonce: [u8; 32],
    },
    Ready,
    Presence {
        device: DeviceId,
        online: bool,
    },
    Deliver {
        from: DeviceId,
        payload: Vec<u8>,
    },
    RoomOpened,
    /// Both sides are present and may start exchanging `RoomSend`s.
    RoomJoined,
    RoomMessage {
        payload: Vec<u8>,
    },
    /// The other side left. The owner keeps the room open.
    RoomPeerLeft,
    RoomError {
        reason: RoomError,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
pub enum RoomError {
    #[error("no device is pairing with this code")]
    NotFound,
    #[error("pairing room is busy")]
    Busy,
    #[error("too many pairing attempts")]
    RateLimited,
}

pub fn encode<T: Serialize>(message: &T) -> Vec<u8> {
    postcard::to_stdvec(message).expect("protocol types always serialize")
}

pub fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, ProtocolError> {
    if bytes.len() > MAX_MESSAGE {
        return Err(ProtocolError::Malformed);
    }
    postcard::from_bytes(bytes).map_err(|_| ProtocolError::Malformed)
}

pub fn is_valid_room(room: &str) -> bool {
    room.len() == ROOM_LEN
        && room
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}

fn auth_transcript(nonce: &[u8; 32], noise_key: &[u8; 32]) -> Vec<u8> {
    [AUTH_CONTEXT, nonce, noise_key].concat()
}

pub fn sign_challenge(key: &SigningKey, noise_key: &[u8; 32], nonce: &[u8; 32]) -> ClientMessage {
    ClientMessage::Authenticate {
        signing_key: key.verifying_key().to_bytes(),
        noise_key: *noise_key,
        signature: key
            .sign(&auth_transcript(nonce, noise_key))
            .to_bytes()
            .to_vec(),
    }
}

/// Checks a challenge response and returns the device it proves.
pub fn verify_challenge(
    nonce: &[u8; 32],
    signing_key: &[u8; 32],
    noise_key: &[u8; 32],
    signature: &[u8],
) -> Result<DeviceId, ProtocolError> {
    let failed = |_| ProtocolError::AuthenticationFailed;
    let key = VerifyingKey::from_bytes(signing_key).map_err(failed)?;
    let signature = Signature::from_slice(signature).map_err(failed)?;
    key.verify_strict(&auth_transcript(nonce, noise_key), &signature)
        .map_err(failed)?;
    Ok(DeviceId::from_keys(signing_key, noise_key))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONCE: [u8; 32] = [7; 32];
    const NOISE_KEY: [u8; 32] = [9; 32];

    fn signed() -> ([u8; 32], Vec<u8>) {
        let key = SigningKey::from_bytes(&[3; 32]);
        match sign_challenge(&key, &NOISE_KEY, &NONCE) {
            ClientMessage::Authenticate {
                signing_key,
                signature,
                ..
            } => (signing_key, signature),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn challenge_proves_the_device_id() {
        let (signing_key, signature) = signed();
        assert_eq!(
            verify_challenge(&NONCE, &signing_key, &NOISE_KEY, &signature),
            Ok(DeviceId::from_keys(&signing_key, &NOISE_KEY))
        );
    }

    #[test]
    fn challenge_rejects_replay_and_swapped_keys() {
        let (signing_key, signature) = signed();
        let rejected = Err(ProtocolError::AuthenticationFailed);
        assert_eq!(
            verify_challenge(&[8; 32], &signing_key, &NOISE_KEY, &signature),
            rejected
        );
        assert_eq!(
            verify_challenge(&NONCE, &signing_key, &[1; 32], &signature),
            rejected
        );
        assert_eq!(
            verify_challenge(&NONCE, &signing_key, &NOISE_KEY, &signature[..10]),
            rejected
        );
    }

    #[test]
    fn messages_round_trip_within_the_limit() {
        let id = DeviceId::from_keys(&[1; 32], &[2; 32]);
        let message = ClientMessage::Send {
            to: id,
            payload: vec![0xff; MAX_PAYLOAD],
        };
        let bytes = encode(&message);
        assert!(bytes.len() <= MAX_MESSAGE);
        assert_eq!(decode::<ClientMessage>(&bytes), Ok(message));
    }

    #[test]
    fn decode_rejects_garbage_and_oversize() {
        assert!(decode::<ClientMessage>(&[0xff; 8]).is_err());
        assert!(decode::<ClientMessage>(&vec![0; MAX_MESSAGE + 1]).is_err());
    }

    #[test]
    fn device_ids_parse_and_do_not_leak_in_debug() {
        let id = DeviceId::from_keys(&[1; 32], &[2; 32]);
        assert_eq!(id.to_string().parse(), Ok(id));
        assert!("abc".parse::<DeviceId>().is_err());
        assert!(format!("{id:?}").len() < 16);
    }

    #[test]
    fn room_names_are_validated() {
        assert!(is_valid_room("A2B3"));
        for bad in ["", "A2B", "a2b3", "A2B3C", "A 2B"] {
            assert!(!is_valid_room(bad), "{bad}");
        }
    }
}
