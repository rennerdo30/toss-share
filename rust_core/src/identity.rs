//! Device identity. Every secret is derived from one random master key.

use ed25519_dalek::SigningKey;
use hkdf::Hkdf;
use sha2::Sha256;
use toss_relay_protocol::{ClientMessage, DeviceId, sign_challenge};
use x25519_dalek::{PublicKey, StaticSecret};
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use crate::error::Result;

pub const KEY_LEN: usize = 32;

const SIGNING_LABEL: &[u8] = b"toss v2 signing key";
const NOISE_LABEL: &[u8] = b"toss v2 noise key";
const STORAGE_LABEL: &[u8] = b"toss v2 storage key";

/// Root secret of a device. It lives in the OS key store.
#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct MasterKey([u8; KEY_LEN]);

impl MasterKey {
    pub fn generate() -> Result<Self> {
        let mut key = Self([0; KEY_LEN]);
        getrandom::fill(&mut key.0)?;
        Ok(key)
    }

    pub fn from_bytes(bytes: [u8; KEY_LEN]) -> Self {
        Self(bytes)
    }

    pub fn as_bytes(&self) -> &[u8; KEY_LEN] {
        &self.0
    }

    pub(crate) fn storage_key(&self) -> Zeroizing<[u8; KEY_LEN]> {
        derive_key(&self.0, STORAGE_LABEL)
    }
}

pub(crate) fn derive_key(secret: &[u8], label: &[u8]) -> Zeroizing<[u8; KEY_LEN]> {
    let mut key = Zeroizing::new([0; KEY_LEN]);
    Hkdf::<Sha256>::new(None, secret)
        .expand(label, key.as_mut())
        .expect("32 bytes is a valid HKDF output length");
    key
}

pub struct Identity {
    signing: SigningKey,
    noise_secret: StaticSecret,
    noise_public: [u8; KEY_LEN],
    id: DeviceId,
}

impl Identity {
    pub fn new(master: &MasterKey) -> Self {
        let signing = SigningKey::from_bytes(&derive_key(&master.0, SIGNING_LABEL));
        let noise_secret = StaticSecret::from(*derive_key(&master.0, NOISE_LABEL));
        let noise_public = PublicKey::from(&noise_secret).to_bytes();
        let id = DeviceId::from_keys(signing.verifying_key().as_bytes(), &noise_public);
        Self {
            signing,
            noise_secret,
            noise_public,
            id,
        }
    }

    pub fn id(&self) -> DeviceId {
        self.id
    }

    pub(crate) fn signing_public(&self) -> [u8; KEY_LEN] {
        self.signing.verifying_key().to_bytes()
    }

    pub(crate) fn noise_secret(&self) -> &[u8; KEY_LEN] {
        self.noise_secret.as_bytes()
    }

    pub(crate) fn answer_relay_challenge(&self, nonce: &[u8; 32]) -> ClientMessage {
        sign_challenge(&self.signing, &self.noise_public, nonce)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_is_stable_for_a_master_key() {
        let master = MasterKey::generate().unwrap();
        assert_eq!(Identity::new(&master).id(), Identity::new(&master).id());
        let other = MasterKey::generate().unwrap();
        assert_ne!(Identity::new(&master).id(), Identity::new(&other).id());
    }

    #[test]
    fn derived_keys_are_independent() {
        let master = MasterKey::from_bytes([1; KEY_LEN]);
        let identity = Identity::new(&master);
        assert_ne!(identity.noise_secret(), &*master.storage_key());
        assert_ne!(identity.noise_secret(), master.as_bytes());
    }
}
