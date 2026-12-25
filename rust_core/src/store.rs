//! SQLite storage. Every value is sealed with a key from the OS key store, so
//! the database file alone reveals nothing and cannot be tampered with to add
//! a trusted device.

use std::path::Path;

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use toss_relay_protocol::DeviceId;

use crate::content::{Content, Preview};
use crate::error::{Error, Result};
use crate::identity::MasterKey;
use crate::settings::Settings;

const NONCE_LEN: usize = 24;
const SETTINGS_KEY: &str = "settings";
const SCHEMA_VERSION: i64 = 2;
/// Larger items stay in history as an entry without content.
const MAX_HISTORY_CONTENT: usize = 10 * 1024 * 1024;

const SCHEMA: &str = "
    CREATE TABLE IF NOT EXISTS kv (key TEXT PRIMARY KEY, sealed BLOB NOT NULL) STRICT;
    CREATE TABLE IF NOT EXISTS peers (id TEXT PRIMARY KEY, sealed BLOB NOT NULL) STRICT;
    CREATE TABLE IF NOT EXISTS history (
        seq INTEGER PRIMARY KEY AUTOINCREMENT,
        id TEXT NOT NULL UNIQUE,
        meta BLOB NOT NULL,
        content BLOB
    ) STRICT;
";

pub type ItemId = [u8; 16];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Peer {
    pub signing_key: [u8; 32],
    pub noise_key: [u8; 32],
    pub name: String,
    pub platform: String,
    pub sync_enabled: bool,
    pub paired_ms: i64,
    pub last_seen_ms: Option<i64>,
}

impl Peer {
    pub fn id(&self) -> DeviceId {
        DeviceId::from_keys(&self.signing_key, &self.noise_key)
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct HistoryEntry {
    pub id: String,
    pub preview: Preview,
    pub created_ms: i64,
    /// Name of the device it came from, or `None` for this device.
    pub source: Option<String>,
    pub has_content: bool,
}

#[derive(Serialize, Deserialize)]
struct HistoryMeta {
    preview: Preview,
    created_ms: i64,
    source: Option<String>,
}

pub struct Store {
    db: Connection,
    cipher: XChaCha20Poly1305,
}

impl Store {
    pub fn open(path: &Path, master: &MasterKey) -> Result<Self> {
        Self::with_connection(Connection::open(path)?, master)
    }

    fn with_connection(db: Connection, master: &MasterKey) -> Result<Self> {
        db.pragma_update(None, "journal_mode", "WAL")?;
        // Deleted history must not linger in free pages.
        db.pragma_update(None, "secure_delete", true)?;
        db.execute_batch(SCHEMA)?;
        db.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        Ok(Self {
            db,
            cipher: XChaCha20Poly1305::new((&*master.storage_key()).into()),
        })
    }

    /// `slot` names the row and column, so sealed values cannot be moved.
    fn seal(&self, slot: &str, plaintext: &[u8]) -> Result<Vec<u8>> {
        let mut nonce = [0u8; NONCE_LEN];
        getrandom::fill(&mut nonce)?;
        let payload = Payload {
            msg: plaintext,
            aad: slot.as_bytes(),
        };
        let ciphertext = self
            .cipher
            .encrypt(&XNonce::from(nonce), payload)
            .map_err(|_| Error::Sealed)?;
        Ok([nonce.as_slice(), &ciphertext].concat())
    }

    fn unseal(&self, slot: &str, sealed: &[u8]) -> Result<Vec<u8>> {
        let (nonce, ciphertext) = sealed
            .split_first_chunk::<NONCE_LEN>()
            .ok_or(Error::Sealed)?;
        let payload = Payload {
            msg: ciphertext,
            aad: slot.as_bytes(),
        };
        self.cipher
            .decrypt(&XNonce::from(*nonce), payload)
            .map_err(|_| Error::Sealed)
    }

    fn seal_value<T: Serialize>(&self, slot: &str, value: &T) -> Result<Vec<u8>> {
        let bytes = postcard::to_stdvec(value).map_err(|_| Error::Sealed)?;
        self.seal(slot, &bytes)
    }

    fn unseal_value<T: DeserializeOwned>(&self, slot: &str, sealed: &[u8]) -> Result<T> {
        postcard::from_bytes(&self.unseal(slot, sealed)?).map_err(|_| Error::Sealed)
    }

    pub fn settings(&self) -> Result<Option<Settings>> {
        let sealed: Option<Vec<u8>> = self
            .db
            .query_row(
                "SELECT sealed FROM kv WHERE key = ?1",
                [SETTINGS_KEY],
                |row| row.get(0),
            )
            .optional()?;
        sealed
            .map(|bytes| self.unseal_value(SETTINGS_KEY, &bytes))
            .transpose()
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO kv (key, sealed) VALUES (?1, ?2)",
            params![SETTINGS_KEY, self.seal_value(SETTINGS_KEY, settings)?],
        )?;
        Ok(())
    }

    pub fn peers(&self) -> Result<Vec<Peer>> {
        let mut statement = self.db.prepare("SELECT id, sealed FROM peers")?;
        let rows = statement.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, Vec<u8>>(1)?))
        })?;
        let mut peers = Vec::new();
        for row in rows {
            let (id, sealed) = row?;
            peers.push(self.unseal_value(&format!("peer/{id}"), &sealed)?);
        }
        Ok(peers)
    }

    pub fn save_peer(&self, peer: &Peer) -> Result<()> {
        let id = peer.id().to_string();
        self.db.execute(
            "INSERT OR REPLACE INTO peers (id, sealed) VALUES (?1, ?2)",
            params![id, self.seal_value(&format!("peer/{id}"), peer)?],
        )?;
        Ok(())
    }

    pub fn remove_peer(&self, id: DeviceId) -> Result<()> {
        self.db
            .execute("DELETE FROM peers WHERE id = ?1", [id.to_string()])?;
        Ok(())
    }

    pub fn add_history(
        &self,
        id: ItemId,
        content: &Content,
        created_ms: i64,
        source: Option<String>,
        keep: u32,
    ) -> Result<()> {
        let id = hex::encode(id);
        let meta = HistoryMeta {
            preview: content.preview(),
            created_ms,
            source,
        };
        let meta = self.seal_value(&format!("history/{id}/meta"), &meta)?;
        let sealed = if content.size() <= MAX_HISTORY_CONTENT {
            Some(self.seal(&format!("history/{id}/content"), &content.encode())?)
        } else {
            None
        };
        self.db.execute(
            "INSERT OR IGNORE INTO history (id, meta, content) VALUES (?1, ?2, ?3)",
            params![id, meta, sealed],
        )?;
        self.trim_history(keep)
    }

    pub fn trim_history(&self, keep: u32) -> Result<()> {
        self.db.execute(
            "DELETE FROM history WHERE seq NOT IN
                (SELECT seq FROM history ORDER BY seq DESC LIMIT ?1)",
            [keep],
        )?;
        Ok(())
    }

    /// Newest first.
    pub fn history(&self) -> Result<Vec<HistoryEntry>> {
        let mut statement = self
            .db
            .prepare("SELECT id, meta, content IS NOT NULL FROM history ORDER BY seq DESC")?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Vec<u8>>(1)?,
                row.get::<_, bool>(2)?,
            ))
        })?;
        let mut entries = Vec::new();
        for row in rows {
            let (id, meta, has_content) = row?;
            let meta: HistoryMeta = self.unseal_value(&format!("history/{id}/meta"), &meta)?;
            entries.push(HistoryEntry {
                id,
                preview: meta.preview,
                created_ms: meta.created_ms,
                source: meta.source,
                has_content,
            });
        }
        Ok(entries)
    }

    pub fn history_content(&self, id: &str) -> Result<Content> {
        let sealed: Option<Vec<u8>> = self
            .db
            .query_row("SELECT content FROM history WHERE id = ?1", [id], |row| {
                row.get(0)
            })
            .optional()?
            .flatten();
        let sealed = sealed.ok_or(Error::NotFound)?;
        Content::decode(&self.unseal(&format!("history/{id}/content"), &sealed)?)
    }

    pub fn remove_history(&self, id: &str) -> Result<()> {
        self.db.execute("DELETE FROM history WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn clear_history(&self) -> Result<()> {
        self.db.execute("DELETE FROM history", [])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> Store {
        Store::with_connection(
            Connection::open_in_memory().unwrap(),
            &MasterKey::from_bytes([1; 32]),
        )
        .unwrap()
    }

    fn peer(n: u8) -> Peer {
        Peer {
            signing_key: [n; 32],
            noise_key: [n; 32],
            name: format!("Peer {n}"),
            platform: "macos".into(),
            sync_enabled: true,
            paired_ms: 1,
            last_seen_ms: None,
        }
    }

    fn add(store: &Store, n: u8, keep: u32) {
        let content = Content::Text(format!("item {n}"));
        store
            .add_history([n; 16], &content, n.into(), None, keep)
            .unwrap();
    }

    #[test]
    fn settings_and_peers_round_trip() {
        let store = store();
        assert_eq!(store.settings().unwrap(), None);
        let settings = Settings::new("Mac");
        store.save_settings(&settings).unwrap();
        assert_eq!(store.settings().unwrap(), Some(settings));

        store.save_peer(&peer(1)).unwrap();
        store.save_peer(&peer(1)).unwrap();
        assert_eq!(store.peers().unwrap(), vec![peer(1)]);
        store.remove_peer(peer(1).id()).unwrap();
        assert!(store.peers().unwrap().is_empty());
    }

    #[test]
    fn history_is_ordered_and_trimmed() {
        let store = store();
        for n in 1..=5 {
            add(&store, n, 3);
        }
        let texts: Vec<_> = store
            .history()
            .unwrap()
            .into_iter()
            .map(|e| e.preview.text)
            .collect();
        assert_eq!(texts, ["item 5", "item 4", "item 3"]);
        let newest = &store.history().unwrap()[0].id;
        assert_eq!(
            store.history_content(newest).unwrap(),
            Content::Text("item 5".into())
        );
        store.remove_history(newest).unwrap();
        assert!(matches!(
            store.history_content(newest),
            Err(Error::NotFound)
        ));
        store.clear_history().unwrap();
        assert!(store.history().unwrap().is_empty());
    }

    #[test]
    fn sealed_values_are_bound_to_their_row() {
        let store = store();
        store.save_peer(&peer(1)).unwrap();
        let other = peer(2).id().to_string();
        store
            .db
            .execute("UPDATE peers SET id = ?1", [other])
            .unwrap();
        assert!(matches!(store.peers(), Err(Error::Sealed)));
    }

    #[test]
    fn file_is_unreadable_without_the_key() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("toss.db");
        {
            let store = Store::open(&path, &MasterKey::from_bytes([1; 32])).unwrap();
            store.save_peer(&peer(1)).unwrap();
            let secret = Content::Text("very secret text".into());
            store.add_history([1; 16], &secret, 0, None, 10).unwrap();
        }
        for file in std::fs::read_dir(dir.path()).unwrap() {
            let bytes = std::fs::read(file.unwrap().path()).unwrap();
            assert!(!bytes.windows(11).any(|w| w == b"very secret"));
        }
        let wrong = Store::open(&path, &MasterKey::from_bytes([2; 32])).unwrap();
        assert!(matches!(wrong.peers(), Err(Error::Sealed)));
    }
}
