//! Functions and types the Flutter app uses.
//!
//! Functions without `sync` run on a worker thread and are futures in Dart.

use std::path::PathBuf;
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::Duration;

use flutter_rust_bridge::frb;
use tokio::runtime::Runtime;
use tokio::sync::broadcast::error::RecvError;
use toss_core as core;

use crate::frb_generated::StreamSink;
use crate::logging;

const KEY_SERVICE: &str = "dev.renner.toss";
const CLIPBOARD_POLL: Duration = Duration::from_millis(400);
const LISTEN: &str = "0.0.0.0:0";

static RUNTIME: LazyLock<Runtime> = LazyLock::new(|| Runtime::new().expect("Tokio runtime"));
static ENGINE: Mutex<Option<core::Engine>> = Mutex::new(None);

/// Reasons a call failed. The app turns these into translated messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApiError {
    NotStarted,
    /// The system key store is locked or missing.
    KeyStore,
    /// Local data exists but does not match the key in the key store.
    DataUnreadable,
    InvalidCode,
    WrongCode,
    DeviceNotFound,
    TooManyAttempts,
    SameDevice,
    InvalidRelay,
    TooLarge,
    NotFound,
    UnsupportedFile,
    Clipboard,
    Internal,
}

impl From<core::Error> for ApiError {
    fn from(error: core::Error) -> Self {
        use core::{Error, PairingError};
        tracing::warn!(%error, "call failed");
        match error {
            Error::KeyStore(_) => Self::KeyStore,
            Error::Sealed => Self::DataUnreadable,
            Error::Pairing(PairingError::InvalidCode) => Self::InvalidCode,
            Error::Pairing(PairingError::WrongCode) => Self::WrongCode,
            Error::Pairing(PairingError::TooManyAttempts) => Self::TooManyAttempts,
            Error::Pairing(PairingError::SameDevice) => Self::SameDevice,
            Error::Pairing(PairingError::NotFound | PairingError::Expired)
            | Error::Closed
            | Error::Timeout
            | Error::Channel => Self::DeviceNotFound,
            Error::Invalid(what) if what.starts_with("relay") => Self::InvalidRelay,
            Error::TooLarge => Self::TooLarge,
            Error::NotFound => Self::NotFound,
            Error::Invalid(_) | Error::Io(_) => Self::UnsupportedFile,
            Error::Clipboard(_) => Self::Clipboard,
            Error::Storage(_) | Error::Random | Error::Network(_) => Self::Internal,
        }
    }
}

type Result<T> = std::result::Result<T, ApiError>;

pub struct StartOptions {
    pub data_dir: String,
    pub download_dir: String,
    pub log_dir: String,
    /// Used until the user picks another name.
    pub device_name: String,
    pub platform: String,
    /// Only on Android and iOS, where the app reads the key from the system
    /// key store itself. Desktop systems are handled here.
    pub master_key: Option<Vec<u8>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PeerRoute {
    Lan,
    Relay,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelayStatus {
    Disabled,
    Connecting,
    Connected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContentKind {
    Text,
    Html,
    Image,
    Files,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub device_name: String,
    pub relay_url: Option<String>,
    pub auto_send: bool,
    pub auto_apply: bool,
    pub sync_text: bool,
    pub sync_images: bool,
    pub sync_files: bool,
    pub max_item_mb: u32,
    pub history_enabled: bool,
    pub history_items: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Peer {
    pub id: String,
    pub name: String,
    pub platform: String,
    /// How the device is connected right now, if at all.
    pub route: Option<PeerRoute>,
    pub sync_enabled: bool,
    pub last_seen_ms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub device_id: String,
    pub settings: Settings,
    pub relay: RelayStatus,
    pub peers: Vec<Peer>,
}

pub struct HistoryItem {
    pub id: String,
    pub kind: ContentKind,
    /// Start of the text, or file names separated by newlines.
    pub preview: String,
    pub size: u64,
    pub created_ms: i64,
    /// Sending device, or `None` for this one.
    pub source: Option<String>,
    pub has_content: bool,
}

pub struct ItemFile {
    pub name: String,
    pub data: Vec<u8>,
}

/// Full content of an item. Only the fields for its kind are filled.
pub struct ItemContent {
    pub kind: ContentKind,
    pub text: Option<String>,
    pub png: Option<Vec<u8>>,
    pub files: Vec<ItemFile>,
}

pub struct PairingOffer {
    pub code: String,
    pub uri: String,
    pub expires_ms: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventKind {
    /// Peers, connections or settings changed.
    StateChanged,
    HistoryChanged,
    /// Sets `device`, `item_id` and `content`.
    ItemReceived,
    /// Sets `device`.
    ItemDelivered,
    ItemTooLarge,
    ItemConfidential,
    ClipboardFailed,
    /// Sets `device`.
    Paired,
    PairingExpired,
    PairingBlocked,
}

/// A plain struct rather than an enum with data, which would pull a code
/// generator into the Flutter build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppEvent {
    pub kind: EventKind,
    pub device: Option<String>,
    pub item_id: Option<String>,
    pub content: Option<ContentKind>,
}

impl From<EventKind> for AppEvent {
    fn from(kind: EventKind) -> Self {
        Self {
            kind,
            device: None,
            item_id: None,
            content: None,
        }
    }
}

impl From<core::ContentKind> for ContentKind {
    fn from(kind: core::ContentKind) -> Self {
        match kind {
            core::ContentKind::Text => Self::Text,
            core::ContentKind::Html => Self::Html,
            core::ContentKind::Image => Self::Image,
            core::ContentKind::Files => Self::Files,
        }
    }
}

impl From<core::Event> for AppEvent {
    fn from(event: core::Event) -> Self {
        use core::{Event, PairingFailure};
        let about = |kind: EventKind, device| Self {
            device: Some(device),
            ..kind.into()
        };
        match event {
            Event::StateChanged => EventKind::StateChanged.into(),
            Event::HistoryChanged => EventKind::HistoryChanged.into(),
            Event::ItemReceived { id, from, kind } => Self {
                item_id: Some(id),
                content: Some(kind.into()),
                ..about(EventKind::ItemReceived, from)
            },
            Event::ItemDelivered { to } => about(EventKind::ItemDelivered, to),
            Event::ItemTooLarge => EventKind::ItemTooLarge.into(),
            Event::ItemConfidential => EventKind::ItemConfidential.into(),
            Event::ClipboardFailed => EventKind::ClipboardFailed.into(),
            Event::Paired { name } => about(EventKind::Paired, name),
            Event::PairingFailed(PairingFailure::Expired) => EventKind::PairingExpired.into(),
            Event::PairingFailed(PairingFailure::TooManyAttempts) => {
                EventKind::PairingBlocked.into()
            }
        }
    }
}

impl From<core::Settings> for Settings {
    fn from(s: core::Settings) -> Self {
        Self {
            device_name: s.device_name,
            relay_url: s.relay_url,
            auto_send: s.auto_send,
            auto_apply: s.auto_apply,
            sync_text: s.sync_text,
            sync_images: s.sync_images,
            sync_files: s.sync_files,
            max_item_mb: s.max_item_mb,
            history_enabled: s.history_enabled,
            history_items: s.history_items,
        }
    }
}

impl From<Settings> for core::Settings {
    fn from(s: Settings) -> Self {
        Self {
            device_name: s.device_name,
            relay_url: s.relay_url,
            auto_send: s.auto_send,
            auto_apply: s.auto_apply,
            sync_text: s.sync_text,
            sync_images: s.sync_images,
            sync_files: s.sync_files,
            max_item_mb: s.max_item_mb,
            history_enabled: s.history_enabled,
            history_items: s.history_items,
        }
    }
}

impl From<core::Snapshot> for Snapshot {
    fn from(s: core::Snapshot) -> Self {
        Self {
            device_id: s.device_id.to_string(),
            settings: s.settings.into(),
            relay: match s.relay {
                core::RelayStatus::Disabled => RelayStatus::Disabled,
                core::RelayStatus::Connecting => RelayStatus::Connecting,
                core::RelayStatus::Connected => RelayStatus::Connected,
            },
            peers: s
                .peers
                .into_iter()
                .map(|p| Peer {
                    id: p.id.to_string(),
                    name: p.name,
                    platform: p.platform,
                    route: p.route.map(|route| match route {
                        core::Route::Lan => PeerRoute::Lan,
                        core::Route::Relay => PeerRoute::Relay,
                    }),
                    sync_enabled: p.sync_enabled,
                    last_seen_ms: p.last_seen_ms,
                })
                .collect(),
        }
    }
}

fn slot() -> MutexGuard<'static, Option<core::Engine>> {
    ENGINE.lock().unwrap_or_else(|e| e.into_inner())
}

fn with_engine<T>(run: impl FnOnce(&core::Engine) -> core::Result<T>) -> Result<T> {
    let _context = RUNTIME.enter();
    let slot = slot();
    run(slot.as_ref().ok_or(ApiError::NotStarted)?).map_err(ApiError::from)
}

fn parse_id(id: &str) -> core::Result<core::DeviceId> {
    id.parse().map_err(|_| core::Error::NotFound)
}

#[frb(init)]
pub fn init_app() {}

/// Writes an error of the app itself to the log. Must not contain anything the
/// user copied.
#[frb(sync)]
pub fn log_error(message: String) {
    tracing::error!("{message}");
}

/// Creates a key for [`StartOptions::master_key`].
pub fn generate_master_key() -> Result<Vec<u8>> {
    Ok(core::MasterKey::generate()?.as_bytes().to_vec())
}

fn master_key(provided: Option<Vec<u8>>) -> core::Result<core::MasterKey> {
    match provided {
        Some(bytes) => bytes
            .try_into()
            .map(core::MasterKey::from_bytes)
            .map_err(|_| core::Error::KeyStore("key has the wrong length".into())),
        None => core::load_or_create_master_key(&*core::os_key_store(KEY_SERVICE)?),
    }
}

/// Starts the engine. Starting again, as a hot restart does, replaces it.
pub fn start(options: StartOptions) -> Result<()> {
    logging::init(&PathBuf::from(&options.log_dir));
    let _context = RUNTIME.enter();
    slot().take();
    let key = master_key(options.master_key)?;
    let config = core::Config {
        data_dir: options.data_dir.into(),
        download_dir: options.download_dir.into(),
        default_name: options.device_name,
        platform: options.platform,
        listen: LISTEN.parse().expect("valid constant address"),
        discovery: true,
        clipboard_poll: CLIPBOARD_POLL,
    };
    let engine = RUNTIME.block_on(core::Engine::start(config, &key, core::system_clipboard()?))?;
    *slot() = Some(engine);
    Ok(())
}

/// Stops syncing, for example before the app quits.
pub fn stop() {
    let _context = RUNTIME.enter();
    slot().take();
}

/// Replaces all connections, after the system had suspended the app.
pub fn reconnect() -> Result<()> {
    with_engine(|engine| {
        engine.reconnect();
        Ok(())
    })
}

/// Events from now on. Call after [`start`].
pub fn events(sink: StreamSink<AppEvent>) -> Result<()> {
    let mut events = with_engine(|engine| Ok(engine.events()))?;
    RUNTIME.spawn(async move {
        loop {
            let event = match events.recv().await {
                Ok(event) => event.into(),
                // Missed some, so have the app reload everything.
                Err(RecvError::Lagged(_)) => {
                    if sink.add(EventKind::HistoryChanged.into()).is_err() {
                        return;
                    }
                    EventKind::StateChanged.into()
                }
                Err(RecvError::Closed) => return,
            };
            if sink.add(event).is_err() {
                return;
            }
        }
    });
    Ok(())
}

#[frb(sync)]
pub fn snapshot() -> Result<Snapshot> {
    with_engine(|engine| Ok(engine.snapshot().into()))
}

pub fn update_settings(settings: Settings) -> Result<()> {
    with_engine(|engine| engine.update_settings(settings.into()))
}

pub fn start_pairing() -> Result<PairingOffer> {
    with_engine(|engine| {
        let offer = engine.start_pairing()?;
        Ok(PairingOffer {
            code: offer.code,
            uri: offer.uri,
            expires_ms: offer.expires_ms,
        })
    })
}

pub fn cancel_pairing() -> Result<()> {
    with_engine(|engine| {
        engine.cancel_pairing();
        Ok(())
    })
}

/// Pairs using a typed code or scanned link. Returns the other device's name.
pub fn join_pairing(input: String) -> Result<String> {
    // Takes many seconds, so the engine must stay available meanwhile.
    let joining = with_engine(|engine| Ok(engine.join_pairing(input)))?;
    RUNTIME.block_on(joining).map_err(ApiError::from)
}

pub fn set_peer_sync(id: String, enabled: bool) -> Result<()> {
    with_engine(|engine| engine.set_peer_sync(parse_id(&id)?, enabled))
}

pub fn remove_peer(id: String) -> Result<()> {
    with_engine(|engine| engine.remove_peer(parse_id(&id)?))
}

pub fn send_text(text: String) -> Result<()> {
    with_engine(|engine| engine.send(core::Content::Text(text)))
}

pub fn send_files(paths: Vec<String>) -> Result<()> {
    let paths: Vec<_> = paths.into_iter().map(PathBuf::from).collect();
    with_engine(|engine| engine.send_files(&paths))
}

/// Sends the system clipboard. Desktop only.
pub fn send_clipboard() -> Result<()> {
    with_engine(|engine| {
        engine.send_clipboard();
        Ok(())
    })
}

pub fn history() -> Result<Vec<HistoryItem>> {
    with_engine(|engine| {
        Ok(engine
            .history()?
            .into_iter()
            .map(|entry| HistoryItem {
                id: entry.id,
                kind: entry.preview.kind.into(),
                preview: entry.preview.text,
                size: entry.preview.size,
                created_ms: entry.created_ms,
                source: entry.source,
                has_content: entry.has_content,
            })
            .collect())
    })
}

pub fn item_content(id: String) -> Result<ItemContent> {
    let content = with_engine(|engine| engine.content(&id))?;
    let mut item = ItemContent {
        kind: content.kind().into(),
        text: None,
        png: None,
        files: Vec::new(),
    };
    match content {
        core::Content::Text(text) | core::Content::Html { text, .. } => item.text = Some(text),
        core::Content::Image(png) => item.png = Some(png),
        core::Content::Files(files) => {
            item.files = files
                .into_iter()
                .map(|file| ItemFile {
                    name: file.name,
                    data: file.data,
                })
                .collect();
        }
    }
    Ok(item)
}

/// Puts an item on the system clipboard. Desktop only.
pub fn copy_item(id: String) -> Result<()> {
    with_engine(|engine| engine.copy(&id))
}

pub fn remove_history_item(id: String) -> Result<()> {
    with_engine(|engine| engine.remove_history(&id))
}

pub fn clear_history() -> Result<()> {
    with_engine(|engine| engine.clear_history())
}
