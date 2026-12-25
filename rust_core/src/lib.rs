//! Toss sync engine.
//!
//! [`Engine`] is the entry point. It owns the device identity, keeps encrypted
//! sessions to paired devices over the local network and the relay, and moves
//! clipboard items between them. See `SPECIFICATION.md` for the protocol.

mod clipboard;
mod content;
mod engine;
mod error;
mod identity;
mod keystore;
mod lan;
mod link;
mod noise;
mod pairing;
mod relay;
mod session;
mod settings;
mod store;
mod time;

pub use clipboard::{Clipboard, MemoryClipboard, NoClipboard, Reading, system_clipboard};
pub use content::{Content, ContentKind, FileItem, Preview};
pub use engine::{Config, Engine, Event, PairingFailure, PairingOffer, PeerView, Route, Snapshot};
pub use error::{Error, Result};
pub use identity::{Identity, MasterKey};
pub use keystore::{KeyStore, MemoryKeyStore, load_or_create_master_key, os_key_store};
pub use pairing::PairingError;
pub use relay::RelayStatus;
pub use settings::Settings;
pub use store::HistoryEntry;
pub use toss_relay_protocol::DeviceId;
