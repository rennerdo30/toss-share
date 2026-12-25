//! Pairing two devices with a short code.
//!
//! The first half of the code names a meeting point and is public. The second
//! half is the password of a SPAKE2 exchange: whoever sits in between, relay
//! included, gets one online guess per attempt and nothing to test offline.
//! The resulting key is mixed into a `Noise_XXpsk0` handshake, in which both
//! devices send each other their long-term keys.

use std::net::SocketAddr;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use snow::Builder;
use spake2::{Ed25519Group, Identity as SpakeId, Password, Spake2};
use tokio::time::timeout;
use toss_relay_protocol::ROOM_LEN;
use url::Url;

use crate::error::{Error, Result};
use crate::identity::{Identity, derive_key};
use crate::link::Link;
use crate::noise::{self, Channel};
use crate::settings::{clean_name, parse_relay_url};
use crate::store::Peer;
use crate::time::now_ms;

/// 32 symbols without the look-alikes 0/O and 1/I.
const ALPHABET: &[u8; 32] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";
const CODE_LEN: usize = 2 * ROOM_LEN;
const PATTERN: &str = "Noise_XXpsk0_25519_ChaChaPoly_BLAKE2s";
const PROLOGUE: &[u8] = b"toss pairing v2";
const PSK_LABEL: &[u8] = b"toss v2 pairing psk";
const JOINER: &[u8] = b"toss joiner";
const HOST: &[u8] = b"toss host";
const DONE: &[u8] = b"paired";
/// An empty frame tells the other side that the code did not match.
const REJECTED: &[u8] = b"";
const URI_SCHEME: &str = "toss";
const URI_HOST: &str = "pair";
const MAX_PLATFORM_CHARS: usize = 16;
const HANG_UP_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PairingError {
    #[error("the code is not valid")]
    InvalidCode,
    #[error("the code does not match")]
    WrongCode,
    #[error("no device found for this code")]
    NotFound,
    #[error("the code expired")]
    Expired,
    #[error("too many failed attempts")]
    TooManyAttempts,
    #[error("a device cannot pair with itself")]
    SameDevice,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Code(String);

impl Code {
    pub fn generate() -> Result<Self> {
        let mut random = [0u8; CODE_LEN];
        getrandom::fill(&mut random)?;
        // 256 is a multiple of 32, so the modulo is unbiased.
        let code = random
            .iter()
            .map(|b| char::from(ALPHABET[usize::from(*b) % ALPHABET.len()]))
            .collect();
        Ok(Self(code))
    }

    /// Accepts any case, spacing and dashes.
    pub fn parse(input: &str) -> Result<Self, PairingError> {
        let code: String = input
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '-')
            .map(|c| c.to_ascii_uppercase())
            .collect();
        let valid = code.len() == CODE_LEN && code.bytes().all(|b| ALPHABET.contains(&b));
        valid.then_some(Self(code)).ok_or(PairingError::InvalidCode)
    }

    pub fn room(&self) -> &str {
        &self.0[..ROOM_LEN]
    }

    fn secret(&self) -> &str {
        &self.0[ROOM_LEN..]
    }

    /// `ABCD-EFGH`
    pub fn display(&self) -> String {
        format!("{}-{}", self.room(), self.secret())
    }
}

/// What a QR code carries, or a plain typed code without hints.
#[derive(Clone, PartialEq, Eq)]
pub struct Invitation {
    pub code: Code,
    pub relay: Option<String>,
    pub address: Option<SocketAddr>,
}

impl Invitation {
    pub fn to_uri(&self) -> String {
        let mut uri =
            Url::parse(&format!("{URI_SCHEME}://{URI_HOST}")).expect("valid constant URI");
        {
            let mut query = uri.query_pairs_mut();
            query.append_pair("code", &self.code.0);
            if let Some(relay) = &self.relay {
                query.append_pair("relay", relay);
            }
            if let Some(address) = &self.address {
                query.append_pair("addr", &address.to_string());
            }
        }
        uri.to_string()
    }

    pub fn parse(input: &str) -> Result<Self, PairingError> {
        let input = input.trim();
        if !input.contains("://") {
            return Ok(Self {
                code: Code::parse(input)?,
                relay: None,
                address: None,
            });
        }
        let uri = Url::parse(input).map_err(|_| PairingError::InvalidCode)?;
        if uri.scheme() != URI_SCHEME || uri.host_str() != Some(URI_HOST) {
            return Err(PairingError::InvalidCode);
        }
        let get = |name| {
            uri.query_pairs()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.into_owned())
        };
        Ok(Self {
            code: Code::parse(&get("code").ok_or(PairingError::InvalidCode)?)?,
            relay: get("relay")
                .and_then(|url| parse_relay_url(&url).ok())
                .map(String::from),
            address: get("addr").and_then(|a| a.parse().ok()),
        })
    }
}

/// How a device introduces itself, protected by the pairing handshake.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Introduction {
    pub signing_key: [u8; 32],
    pub name: String,
    pub platform: String,
    pub relay: Option<String>,
}

impl Introduction {
    fn encode(&self) -> Vec<u8> {
        postcard::to_stdvec(self).expect("introduction always serializes")
    }
}

#[derive(Debug)]
pub struct Paired {
    pub peer: Peer,
    /// Relay the other device uses.
    pub relay: Option<String>,
}

fn finish(identity: &Identity, noise_key: [u8; 32], payload: &[u8]) -> Result<Paired> {
    let intro: Introduction = postcard::from_bytes(payload).map_err(|_| Error::Channel)?;
    let peer = Peer {
        signing_key: intro.signing_key,
        noise_key,
        name: clean_name(&intro.name),
        platform: clean_name(&intro.platform)
            .chars()
            .take(MAX_PLATFORM_CHARS)
            .collect(),
        sync_enabled: true,
        paired_ms: now_ms(),
        last_seen_ms: None,
    };
    if peer.id() == identity.id() {
        return Err(PairingError::SameDevice.into());
    }
    let relay = intro
        .relay
        .and_then(|url| parse_relay_url(&url).ok())
        .map(String::from);
    Ok(Paired { peer, relay })
}

fn spake_ids(code: &Code) -> (Password, SpakeId, SpakeId) {
    let bind = |role: &[u8]| SpakeId::new(&[role, code.room().as_bytes()].concat());
    (Password::new(code.secret()), bind(JOINER), bind(HOST))
}

fn handshake<'a>(identity: &'a Identity, psk: &'a [u8; 32]) -> Result<Builder<'a>> {
    Ok(Builder::new(PATTERN.parse()?)
        .local_private_key(identity.noise_secret())?
        .psk(0, psk)?
        .prologue(PROLOGUE)?)
}

/// Runs on the device that displays the code. A [`PairingError::WrongCode`]
/// means a guess was spent and must be counted by the caller.
pub async fn host(
    identity: &Identity,
    code: &Code,
    intro: &Introduction,
    mut link: Link,
) -> Result<Paired> {
    let (password, joiner, host) = spake_ids(code);
    let (spake, message) = Spake2::<Ed25519Group>::start_b(&password, &joiner, &host);
    let theirs = link.recv().await?;
    let shared = spake.finish(&theirs).map_err(|_| Error::Channel)?;
    link.send(message).await?;

    let psk = derive_key(&shared, PSK_LABEL);
    let mut state = handshake(identity, &psk)?.build_responder()?;
    match noise::read_handshake(&mut state, &mut link).await {
        Ok(_) => {}
        Err(Error::Closed) => return Err(Error::Closed),
        Err(_) => {
            let _ = link.send(REJECTED.to_vec()).await;
            // Give the rejection time to arrive before the link goes away.
            let _ = timeout(HANG_UP_TIMEOUT, link.recv()).await;
            return Err(PairingError::WrongCode.into());
        }
    }
    noise::write_handshake(&mut state, &link, &intro.encode()).await?;
    let payload = noise::read_handshake(&mut state, &mut link).await?;
    let paired = finish(identity, noise::remote_static(&state)?, &payload)?;
    let mut channel = Channel::new(state, link)?;
    channel.sender.send(DONE).await?;
    // The joiner hangs up once it has the confirmation. Leaving earlier could
    // tear down the connection underneath it.
    let _ = timeout(HANG_UP_TIMEOUT, channel.receiver.recv()).await;
    Ok(paired)
}

/// Runs on the device where the code is entered.
pub async fn join(
    identity: &Identity,
    code: &Code,
    intro: &Introduction,
    mut link: Link,
) -> Result<Paired> {
    let (password, joiner, host) = spake_ids(code);
    let (spake, message) = Spake2::<Ed25519Group>::start_a(&password, &joiner, &host);
    link.send(message).await?;
    let theirs = link.recv().await?;
    let shared = spake.finish(&theirs).map_err(|_| Error::Channel)?;

    let psk = derive_key(&shared, PSK_LABEL);
    let mut state = handshake(identity, &psk)?.build_initiator()?;
    noise::write_handshake(&mut state, &link, &[]).await?;
    let payload = match noise::read_handshake(&mut state, &mut link).await {
        Ok(payload) => payload,
        Err(Error::Closed) => return Err(Error::Closed),
        Err(_) => return Err(PairingError::WrongCode.into()),
    };
    let paired = finish(identity, noise::remote_static(&state)?, &payload)?;
    noise::write_handshake(&mut state, &link, &intro.encode()).await?;
    // Trust the host only once it confirms that it trusts us.
    let mut channel = Channel::new(state, link)?;
    if channel.receiver.recv().await? != DONE {
        return Err(Error::Channel);
    }
    Ok(paired)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::MasterKey;

    fn identity(n: u8) -> Identity {
        Identity::new(&MasterKey::from_bytes([n; 32]))
    }

    fn intro(identity: &Identity, name: &str) -> Introduction {
        Introduction {
            signing_key: identity.signing_public(),
            name: name.into(),
            platform: "test".into(),
            relay: None,
        }
    }

    async fn attempt(
        host_id: &Identity,
        join_id: &Identity,
        code_a: &str,
        code_b: &str,
    ) -> (Result<Paired>, Result<Paired>) {
        let (a, b) = Link::pair();
        let (code_a, code_b) = (Code::parse(code_a).unwrap(), Code::parse(code_b).unwrap());
        let (host_intro, join_intro) = (intro(host_id, "Host"), intro(join_id, "Joiner"));
        tokio::join!(
            host(host_id, &code_a, &host_intro, a),
            join(join_id, &code_b, &join_intro, b)
        )
    }

    #[tokio::test]
    async fn both_sides_learn_each_other() {
        let (h, j) = (identity(1), identity(2));
        let (hosted, joined) = attempt(&h, &j, "ABCD-2345", "abcd 2345").await;
        let (hosted, joined) = (hosted.unwrap().peer, joined.unwrap().peer);
        assert_eq!((hosted.id(), hosted.name.as_str()), (j.id(), "Joiner"));
        assert_eq!((joined.id(), joined.name.as_str()), (h.id(), "Host"));
    }

    #[tokio::test]
    async fn wrong_code_fails_on_both_sides() {
        let (h, j) = (identity(1), identity(2));
        let (hosted, joined) = attempt(&h, &j, "ABCD-2345", "ABCD-2346").await;
        for result in [hosted, joined] {
            assert!(matches!(
                result,
                Err(Error::Pairing(PairingError::WrongCode))
            ));
        }
    }

    #[tokio::test]
    async fn self_pairing_is_refused() {
        let me = identity(1);
        let (hosted, joined) = attempt(&me, &me, "ABCD-2345", "ABCD-2345").await;
        assert!(hosted.is_err() && joined.is_err());
    }

    #[test]
    fn codes_parse_and_display() {
        let code = Code::generate().unwrap();
        assert!(Code::parse(&code.display()).unwrap() == code);
        for bad in ["", "ABCD", "ABCD-234O", "ABCD-23456", "ÄBCD-234"] {
            assert!(Code::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn invitations_round_trip() {
        let invitation = Invitation {
            code: Code::generate().unwrap(),
            relay: Some("wss://relay.example.com/".into()),
            address: Some("192.168.1.2:4000".parse().unwrap()),
        };
        assert!(Invitation::parse(&invitation.to_uri()).unwrap() == invitation);
        assert!(Invitation::parse("https://evil.example/?code=ABCD2345").is_err());
        // An insecure relay hint is dropped, not trusted.
        let parsed =
            Invitation::parse("toss://pair?code=ABCD2345&relay=ws://evil.example").unwrap();
        assert_eq!(parsed.relay, None);
    }
}
