//! Encrypted channels between paired devices.
//!
//! `Noise_IK` authenticates both sides by their static keys and gives every
//! session fresh keys, so recorded traffic stays safe if a device key leaks.

use std::sync::Arc;

use snow::{Builder, HandshakeState, StatelessTransportState};
use tokio::sync::mpsc;

use crate::error::{Error, Result};
use crate::identity::Identity;
use crate::link::{Frame, Link, MAX_FRAME};

const PATTERN: &str = "Noise_IK_25519_ChaChaPoly_BLAKE2s";
const PROLOGUE: &[u8] = b"toss session v2";
const TAG_LEN: usize = 16;

/// Most plaintext one frame can carry.
pub const MAX_PLAINTEXT: usize = MAX_FRAME - TAG_LEN;

/// Frames are ordered and lossless on both transports, so each direction just
/// counts. Any replay, reordering or loss makes decryption fail.
pub struct Sender {
    state: Arc<StatelessTransportState>,
    nonce: u64,
    tx: mpsc::Sender<Frame>,
}

pub struct Receiver {
    state: Arc<StatelessTransportState>,
    nonce: u64,
    rx: mpsc::Receiver<Frame>,
}

pub struct Channel {
    pub sender: Sender,
    pub receiver: Receiver,
}

impl Sender {
    pub async fn send(&mut self, plaintext: &[u8]) -> Result<()> {
        let mut frame = vec![0; plaintext.len() + TAG_LEN];
        let len = self
            .state
            .write_message(self.nonce, plaintext, &mut frame)?;
        frame.truncate(len);
        self.nonce += 1;
        self.tx.send(frame).await.map_err(|_| Error::Closed)
    }
}

impl Receiver {
    pub async fn recv(&mut self) -> Result<Vec<u8>> {
        let frame = self.rx.recv().await.ok_or(Error::Closed)?;
        let mut plaintext = vec![0; frame.len()];
        let len = self
            .state
            .read_message(self.nonce, &frame, &mut plaintext)?;
        plaintext.truncate(len);
        self.nonce += 1;
        Ok(plaintext)
    }
}

impl Channel {
    pub fn new(state: HandshakeState, link: Link) -> Result<Self> {
        let state = Arc::new(state.into_stateless_transport_mode()?);
        Ok(Self {
            sender: Sender {
                state: state.clone(),
                nonce: 0,
                tx: link.tx,
            },
            receiver: Receiver {
                state,
                nonce: 0,
                rx: link.rx,
            },
        })
    }
}

/// Sends the next handshake message, carrying `payload`.
pub async fn write_handshake(
    state: &mut HandshakeState,
    link: &Link,
    payload: &[u8],
) -> Result<()> {
    let mut frame = vec![0; MAX_FRAME];
    let len = state.write_message(payload, &mut frame)?;
    frame.truncate(len);
    link.send(frame).await
}

/// Receives the next handshake message and returns its payload.
pub async fn read_handshake(state: &mut HandshakeState, link: &mut Link) -> Result<Vec<u8>> {
    let frame = link.recv().await?;
    let mut payload = vec![0; MAX_FRAME];
    let len = state.read_message(&frame, &mut payload)?;
    payload.truncate(len);
    Ok(payload)
}

pub fn remote_static(state: &HandshakeState) -> Result<[u8; 32]> {
    state
        .get_remote_static()
        .and_then(|key| key.try_into().ok())
        .ok_or(Error::Channel)
}

fn builder(identity: &Identity) -> Result<Builder<'_>> {
    Ok(Builder::new(PATTERN.parse()?)
        .local_private_key(identity.noise_secret())?
        .prologue(PROLOGUE)?)
}

pub async fn connect(identity: &Identity, peer_key: &[u8; 32], mut link: Link) -> Result<Channel> {
    let mut state = builder(identity)?
        .remote_public_key(peer_key)?
        .build_initiator()?;
    write_handshake(&mut state, &link, &[]).await?;
    read_handshake(&mut state, &mut link).await?;
    Channel::new(state, link)
}

/// Answers a handshake, but only for a key `is_trusted` accepts. Strangers get
/// no reply at all.
///
/// The first handshake message can be replayed. A caller must not act on the
/// channel before it has received something through it.
pub async fn accept(
    identity: &Identity,
    mut link: Link,
    is_trusted: impl Fn(&[u8; 32]) -> bool,
) -> Result<([u8; 32], Channel)> {
    let mut state = builder(identity)?.build_responder()?;
    read_handshake(&mut state, &mut link).await?;
    let peer = remote_static(&state)?;
    if !is_trusted(&peer) {
        return Err(Error::Channel);
    }
    write_handshake(&mut state, &link, &[]).await?;
    Ok((peer, Channel::new(state, link)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::MasterKey;

    fn identity(n: u8) -> Identity {
        Identity::new(&MasterKey::from_bytes([n; 32]))
    }

    fn public(identity: &Identity) -> [u8; 32] {
        x25519_dalek::PublicKey::from(&x25519_dalek::StaticSecret::from(*identity.noise_secret()))
            .to_bytes()
    }

    #[tokio::test]
    async fn paired_devices_exchange_data() {
        let (alice, bob) = (identity(1), identity(2));
        let (a, b) = Link::pair();
        let (alice_key, bob_key) = (public(&alice), public(&bob));
        let (a, b) = tokio::join!(
            connect(&alice, &bob_key, a),
            accept(&bob, b, |key| *key == alice_key)
        );
        let (mut a, (peer, mut b)) = (a.unwrap(), b.unwrap());
        assert_eq!(peer, alice_key);
        a.sender.send(b"one").await.unwrap();
        a.sender.send(&vec![7; MAX_PLAINTEXT]).await.unwrap();
        assert_eq!(b.receiver.recv().await.unwrap(), b"one");
        assert_eq!(b.receiver.recv().await.unwrap().len(), MAX_PLAINTEXT);
        b.sender.send(b"back").await.unwrap();
        assert_eq!(a.receiver.recv().await.unwrap(), b"back");
    }

    #[tokio::test]
    async fn strangers_are_rejected() {
        let (alice, bob) = (identity(1), identity(2));
        let (a, b) = Link::pair();
        let bob_key = public(&bob);
        let (a, b) = tokio::join!(connect(&alice, &bob_key, a), accept(&bob, b, |_| false));
        assert!(a.is_err() && b.is_err());
    }

    #[tokio::test]
    async fn an_impostor_cannot_answer() {
        let (alice, bob, mallory) = (identity(1), identity(2), identity(3));
        let (a, m) = Link::pair();
        let bob_key = public(&bob);
        let (a, m) = tokio::join!(connect(&alice, &bob_key, a), accept(&mallory, m, |_| true));
        assert!(a.is_err() && m.is_err());
    }

    #[tokio::test]
    async fn tampered_and_replayed_frames_fail() {
        let (alice, bob) = (identity(1), identity(2));
        let (a, mut wire_a) = Link::pair();
        let (wire_b, b) = Link::pair();
        let mut wire_b = wire_b;
        let bob_key = public(&bob);
        let relay = async {
            wire_b.send(wire_a.recv().await.unwrap()).await.unwrap();
            wire_a.send(wire_b.recv().await.unwrap()).await.unwrap();
        };
        let (a, b, ()) = tokio::join!(
            connect(&alice, &bob_key, a),
            accept(&bob, b, |_| true),
            relay
        );
        let (mut a, (_, mut b)) = (a.unwrap(), b.unwrap());

        a.sender.send(b"pay 1").await.unwrap();
        let frame = wire_a.recv().await.unwrap();
        wire_b.send(frame.clone()).await.unwrap();
        assert_eq!(b.receiver.recv().await.unwrap(), b"pay 1");
        wire_b.send(frame).await.unwrap();
        assert!(b.receiver.recv().await.is_err(), "replay must fail");

        a.sender.send(b"pay 2").await.unwrap();
        let mut frame = wire_a.recv().await.unwrap();
        frame[0] ^= 1;
        wire_b.send(frame).await.unwrap();
        assert!(b.receiver.recv().await.is_err(), "tampering must fail");
    }
}
