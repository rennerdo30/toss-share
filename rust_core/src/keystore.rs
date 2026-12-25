//! Where the master key lives.

use std::sync::Mutex;

use zeroize::Zeroizing;

use crate::error::{Error, Result};
use crate::identity::{KEY_LEN, MasterKey};

pub trait KeyStore {
    fn load(&self) -> Result<Option<MasterKey>>;
    fn save(&self, key: &MasterKey) -> Result<()>;
}

/// Loads the master key, creating it on first start.
///
/// Any failure other than "no key yet" is returned. Generating a replacement
/// for a key that merely could not be read would orphan every paired device.
pub fn load_or_create_master_key(store: &dyn KeyStore) -> Result<MasterKey> {
    if let Some(key) = store.load()? {
        return Ok(key);
    }
    let key = MasterKey::generate()?;
    store.save(&key)?;
    match store.load()? {
        Some(saved) if saved.as_bytes() == key.as_bytes() => Ok(key),
        _ => Err(Error::KeyStore("the key was not persisted".into())),
    }
}

fn parse_key(bytes: Vec<u8>) -> Result<MasterKey> {
    let bytes = Zeroizing::new(bytes);
    let key: [u8; KEY_LEN] = bytes
        .as_slice()
        .try_into()
        .map_err(|_| Error::KeyStore("stored key has the wrong length".into()))?;
    Ok(MasterKey::from_bytes(key))
}

/// Keychain on Apple platforms, Credential Manager on Windows, Secret Service
/// on Linux. On mobile systems the app reads the key and hands it over.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn os_key_store(service: &str) -> Result<Box<dyn KeyStore>> {
    const ACCOUNT: &str = "master-key-v2";

    struct OsKeyStore(keyring::Entry);

    impl KeyStore for OsKeyStore {
        fn load(&self) -> Result<Option<MasterKey>> {
            match self.0.get_secret() {
                Ok(bytes) => parse_key(bytes).map(Some),
                Err(keyring::Error::NoEntry) => Ok(None),
                Err(error) => Err(Error::KeyStore(error.to_string())),
            }
        }

        fn save(&self, key: &MasterKey) -> Result<()> {
            self.0
                .set_secret(key.as_bytes())
                .map_err(|e| Error::KeyStore(e.to_string()))
        }
    }

    let entry =
        keyring::Entry::new(service, ACCOUNT).map_err(|e| Error::KeyStore(e.to_string()))?;
    Ok(Box::new(OsKeyStore(entry)))
}

#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn os_key_store(_service: &str) -> Result<Box<dyn KeyStore>> {
    let _ = parse_key;
    Err(Error::KeyStore(
        "provided by the app on mobile systems".into(),
    ))
}

/// Keeps the key in memory only. For tests.
#[derive(Default)]
pub struct MemoryKeyStore(Mutex<Option<MasterKey>>);

impl KeyStore for MemoryKeyStore {
    fn load(&self) -> Result<Option<MasterKey>> {
        Ok(self.0.lock().expect("key lock").clone())
    }

    fn save(&self, key: &MasterKey) -> Result<()> {
        *self.0.lock().expect("key lock") = Some(key.clone());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Broken;

    impl KeyStore for Broken {
        fn load(&self) -> Result<Option<MasterKey>> {
            Err(Error::KeyStore("locked".into()))
        }
        fn save(&self, _: &MasterKey) -> Result<()> {
            panic!("must not overwrite a key that could not be read");
        }
    }

    #[test]
    fn key_is_created_once() {
        let store = MemoryKeyStore::default();
        let first = load_or_create_master_key(&store).unwrap();
        let second = load_or_create_master_key(&store).unwrap();
        assert_eq!(first.as_bytes(), second.as_bytes());
    }

    #[test]
    fn unreadable_key_is_never_replaced() {
        assert!(load_or_create_master_key(&Broken).is_err());
    }

    #[test]
    fn wrong_length_is_rejected() {
        assert!(parse_key(vec![0; 5]).is_err());
        assert!(parse_key(vec![0; KEY_LEN]).is_ok());
    }
}
