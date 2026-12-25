//! Ties identity, storage, clipboard, pairing and connections together.

mod clipboard_worker;
mod pairing_flow;
mod peers;

use std::collections::{HashMap, HashSet, VecDeque};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, RwLock};
use std::time::Duration;

use tokio::net::TcpListener;
use tokio::sync::{broadcast, mpsc, oneshot, watch};
use tokio::task::AbortHandle;
use tokio::time::Instant;
use toss_relay_protocol::DeviceId;

use crate::clipboard::Clipboard;
use crate::content::{Content, ContentKind};
use crate::error::{Error, Result};
use crate::identity::{Identity, MasterKey};
use crate::lan::{self, Discovery, Opening};
use crate::relay::{self, RelayStatus, RoomRequest, Wishes};
use crate::session::{Hello, Outgoing, OutgoingItem};
use crate::settings::{Settings, parse_relay_url};
use crate::store::{HistoryEntry, ItemId, Peer, Store};
use crate::time::now_ms;

pub use pairing_flow::{PairingFailure, PairingOffer};

use clipboard_worker::ClipboardWorker;
use pairing_flow::ActivePairing;
use peers::Role;

const DATABASE_FILE: &str = "toss-v2.db";
const EVENT_BUFFER: usize = 256;
/// An undelivered item is still sent if the peer shows up within this time.
/// Older copies would only surprise the user.
const PENDING_LIFETIME: Duration = Duration::from_secs(10 * 60);
/// Recently received item IDs, kept because an item can arrive on two routes.
const SEEN_ITEMS: usize = 128;

pub struct Config {
    pub data_dir: PathBuf,
    /// Where received files are saved.
    pub download_dir: PathBuf,
    /// Used until the user picks another name.
    pub default_name: String,
    pub platform: String,
    /// Address to listen on for direct connections.
    pub listen: SocketAddr,
    /// Find devices on the local network automatically.
    pub discovery: bool,
    pub clipboard_poll: Duration,
}

/// How a device is reached. Declared in order of preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Route {
    Lan,
    Relay,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerView {
    pub id: DeviceId,
    pub name: String,
    pub platform: String,
    pub route: Option<Route>,
    pub sync_enabled: bool,
    pub last_seen_ms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub device_id: DeviceId,
    pub settings: Settings,
    pub relay: RelayStatus,
    pub peers: Vec<PeerView>,
}

/// Something the UI may want to react to. None of these carry content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// Peers, connections or settings changed. Fetch a new [`Snapshot`].
    StateChanged,
    HistoryChanged,
    ItemReceived {
        id: String,
        from: String,
        kind: ContentKind,
    },
    ItemDelivered {
        to: String,
    },
    /// A local copy or a received item exceeded the size limit.
    ItemTooLarge,
    /// A local copy was marked confidential and stays on this device.
    ItemConfidential,
    ClipboardFailed,
    Paired {
        name: String,
    },
    PairingFailed(PairingFailure),
}

struct SessionHandle {
    id: u64,
    initiated_here: bool,
    outbox: mpsc::Sender<Outgoing>,
    /// Dropping this ends the session.
    _alive: oneshot::Sender<()>,
}

struct Pending {
    item: Arc<OutgoingItem>,
    since: Instant,
}

struct Inner {
    config: Config,
    identity: Arc<Identity>,
    store: Mutex<Store>,
    settings: RwLock<Settings>,
    peers: RwLock<HashMap<DeviceId, Peer>>,
    sessions: Mutex<HashMap<(DeviceId, Route), SessionHandle>>,
    next_session: AtomicU64,
    pending: Mutex<HashMap<DeviceId, Pending>>,
    seen: Mutex<VecDeque<ItemId>>,
    latest: Mutex<Option<(String, Content)>>,
    clipboard: ClipboardWorker,
    events: broadcast::Sender<Event>,
    discovery: Option<Arc<Discovery>>,
    listen: SocketAddr,
    /// Addresses learned from pairing, for networks that block mDNS.
    known_addresses: Mutex<HashMap<DeviceId, SocketAddr>>,
    dialing: Mutex<HashSet<DeviceId>>,
    watched: watch::Sender<Vec<DeviceId>>,
    room: watch::Sender<Option<RoomRequest>>,
    relay_status: watch::Sender<RelayStatus>,
    relay_task: Mutex<Option<AbortHandle>>,
    pairing: Mutex<Option<ActivePairing>>,
    tasks: Mutex<Vec<AbortHandle>>,
    runtime: tokio::runtime::Handle,
}

/// A poisoned lock means another thread panicked mid-update. The guarded data
/// is simple enough to stay valid, so carry on rather than cascade the panic.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

fn new_item_id() -> Result<ItemId> {
    let mut id = ItemId::default();
    getrandom::fill(&mut id)?;
    Ok(id)
}

/// A running Toss device. Dropping it stops everything.
pub struct Engine(Arc<Inner>);

impl Engine {
    /// Must be called from within a Tokio runtime.
    pub async fn start(
        config: Config,
        master: &MasterKey,
        clipboard: Box<dyn Clipboard>,
    ) -> Result<Self> {
        std::fs::create_dir_all(&config.data_dir)?;
        let store = Store::open(&config.data_dir.join(DATABASE_FILE), master)?;
        let settings = match store.settings()? {
            Some(settings) => settings,
            None => {
                let settings = Settings::new(&config.default_name);
                store.save_settings(&settings)?;
                settings
            }
        };
        let peers: HashMap<_, _> = store.peers()?.into_iter().map(|p| (p.id(), p)).collect();
        let identity = Arc::new(Identity::new(master));
        let listener = TcpListener::bind(config.listen).await?;
        let listen = listener.local_addr()?;
        let discovery = if config.discovery {
            // The relay and known addresses still work without mDNS.
            Discovery::start(identity.id(), listen.port())
                .inspect_err(|error| tracing::warn!(%error, "local discovery unavailable"))
                .ok()
        } else {
            None
        };

        let (worker, commands) = ClipboardWorker::new();
        let poll = config.clipboard_poll;
        let inner = Arc::new(Inner {
            watched: watch::Sender::new(peers.keys().copied().collect()),
            config,
            identity,
            store: Mutex::new(store),
            settings: RwLock::new(settings),
            peers: RwLock::new(peers),
            sessions: Mutex::default(),
            next_session: AtomicU64::default(),
            pending: Mutex::default(),
            seen: Mutex::default(),
            latest: Mutex::default(),
            clipboard: worker,
            events: broadcast::Sender::new(EVENT_BUFFER),
            discovery,
            listen,
            known_addresses: Mutex::default(),
            dialing: Mutex::default(),
            room: watch::Sender::new(None),
            relay_status: watch::Sender::new(RelayStatus::Disabled),
            relay_task: Mutex::default(),
            pairing: Mutex::default(),
            tasks: Mutex::default(),
            runtime: tokio::runtime::Handle::current(),
        });
        clipboard_worker::spawn(clipboard, commands, Arc::downgrade(&inner), poll)?;
        inner.spawn_listener(listener);
        inner.spawn_dialer();
        inner.spawn_relay_status_events();
        inner.restart_relay();
        tracing::info!(device = ?inner.identity.id(), "engine started");
        Ok(Self(inner))
    }

    pub fn device_id(&self) -> DeviceId {
        self.0.identity.id()
    }

    pub fn listen_address(&self) -> SocketAddr {
        self.0.listen
    }

    pub fn events(&self) -> broadcast::Receiver<Event> {
        self.0.events.subscribe()
    }

    pub fn snapshot(&self) -> Snapshot {
        let mut peers: Vec<_> = self
            .0
            .peers
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .map(|(id, peer)| PeerView {
                id: *id,
                name: peer.name.clone(),
                platform: peer.platform.clone(),
                route: self.0.route_to(*id),
                sync_enabled: peer.sync_enabled,
                last_seen_ms: peer.last_seen_ms,
            })
            .collect();
        peers.sort_by_key(|p| (p.name.to_lowercase(), p.id));
        Snapshot {
            device_id: self.device_id(),
            settings: self.0.settings(),
            relay: *self.0.relay_status.borrow(),
            peers,
        }
    }

    pub fn update_settings(&self, settings: Settings) -> Result<()> {
        self.0.update_settings(settings)
    }

    /// Sends content to all enabled devices, whether or not automatic sending
    /// is on.
    pub fn send(&self, content: Content) -> Result<()> {
        if content.is_empty() {
            return Err(Error::Invalid("nothing to send"));
        }
        if content.size() > self.0.settings().max_item_bytes() {
            return Err(Error::TooLarge);
        }
        self.0.dispatch(content)
    }

    pub fn send_files(&self, paths: &[PathBuf]) -> Result<()> {
        self.send(Content::from_paths(
            paths,
            self.0.settings().max_item_bytes(),
        )?)
    }

    /// Sends whatever is on the clipboard now.
    pub fn send_clipboard(&self) {
        self.0.clipboard.send_current();
    }

    pub fn history(&self) -> Result<Vec<HistoryEntry>> {
        lock(&self.0.store).history()
    }

    /// Content of a received or stored item.
    pub fn content(&self, id: &str) -> Result<Content> {
        if let Some((latest, content)) = &*lock(&self.0.latest)
            && latest == id
        {
            return Ok(content.clone());
        }
        lock(&self.0.store).history_content(id)
    }

    /// Puts an item back on the local clipboard without sending it again.
    pub fn copy(&self, id: &str) -> Result<()> {
        self.0.clipboard.write(self.content(id)?);
        Ok(())
    }

    pub fn remove_history(&self, id: &str) -> Result<()> {
        lock(&self.0.store).remove_history(id)?;
        self.0.emit(Event::HistoryChanged);
        Ok(())
    }

    pub fn clear_history(&self) -> Result<()> {
        lock(&self.0.store).clear_history()?;
        *lock(&self.0.latest) = None;
        self.0.emit(Event::HistoryChanged);
        Ok(())
    }

    pub fn set_peer_sync(&self, id: DeviceId, enabled: bool) -> Result<()> {
        self.0.update_peer(id, |peer| peer.sync_enabled = enabled)?;
        if !enabled {
            lock(&self.0.pending).remove(&id);
        }
        Ok(())
    }

    /// Unpairs a device and tells it so if it is connected.
    pub fn remove_peer(&self, id: DeviceId) -> Result<()> {
        self.0.remove_peer(id, true)
    }

    /// Replaces all connections right away. Systems silently cut connections of
    /// suspended apps, which would otherwise take a while to notice.
    pub fn reconnect(&self) {
        lock(&self.0.sessions).clear();
        self.0.restart_relay();
        self.0.emit(Event::StateChanged);
    }

    pub fn start_pairing(&self) -> Result<PairingOffer> {
        self.0.start_pairing()
    }

    pub fn cancel_pairing(&self) {
        self.0.cancel_pairing();
    }

    /// Pairs using a typed code or a scanned link. Returns the other device's
    /// name.
    ///
    /// The future does not borrow the engine, because joining takes a while.
    pub fn join_pairing(
        &self,
        input: String,
    ) -> impl Future<Output = Result<String>> + Send + use<> {
        let inner = self.0.clone();
        async move { inner.join_pairing(&input).await }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.0.cancel_pairing();
        for task in lock(&self.0.tasks).drain(..) {
            task.abort();
        }
        if let Some(task) = lock(&self.0.relay_task).take() {
            task.abort();
        }
        lock(&self.0.sessions).clear();
        self.0.clipboard.stop();
    }
}

impl Inner {
    fn emit(&self, event: Event) {
        // Fails only when nobody is listening.
        let _ = self.events.send(event);
    }

    fn settings(&self) -> Settings {
        self.settings
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn hello(&self) -> Hello {
        Hello {
            name: self.settings().device_name,
            platform: self.config.platform.clone(),
        }
    }

    fn update_settings(self: &Arc<Self>, settings: Settings) -> Result<()> {
        let settings = settings.validated()?;
        lock(&self.store).save_settings(&settings)?;
        let old = std::mem::replace(
            &mut *self.settings.write().unwrap_or_else(|e| e.into_inner()),
            settings.clone(),
        );
        if old.relay_url != settings.relay_url {
            self.restart_relay();
        }
        if old.device_name != settings.device_name {
            for session in lock(&self.sessions).values() {
                let _ = session.outbox.try_send(Outgoing::Hello(self.hello()));
            }
        }
        if settings.history_items < old.history_items {
            lock(&self.store).trim_history(settings.history_items)?;
            self.emit(Event::HistoryChanged);
        }
        self.emit(Event::StateChanged);
        Ok(())
    }

    fn track(&self, task: AbortHandle) {
        lock(&self.tasks).push(task);
    }

    fn spawn_listener(self: &Arc<Self>, listener: TcpListener) {
        let weak = Arc::downgrade(self);
        let task = tokio::spawn(lan::listen(listener, move |opening, link| {
            let Some(inner) = weak.upgrade() else { return };
            match opening {
                Opening::Session => inner.spawn_session(Route::Lan, link, Role::Responder),
                Opening::Pairing { room } => inner.offer_pairing_link(&room, link),
            }
        }));
        self.track(task.abort_handle());
    }

    fn spawn_relay_status_events(self: &Arc<Self>) {
        let mut status = self.relay_status.subscribe();
        let events = self.events.clone();
        let task = tokio::spawn(async move {
            while status.changed().await.is_ok() {
                let _ = events.send(Event::StateChanged);
            }
        });
        self.track(task.abort_handle());
    }

    fn restart_relay(self: &Arc<Self>) {
        let mut current = lock(&self.relay_task);
        if let Some(task) = current.take() {
            task.abort();
        }
        let url = self
            .settings()
            .relay_url
            .and_then(|url| parse_relay_url(&url).ok());
        let Some(url) = url else {
            self.relay_status.send_replace(RelayStatus::Disabled);
            return;
        };
        let wishes = Wishes {
            peers: self.watched.subscribe(),
            room: self.room.subscribe(),
        };
        let weak = Arc::downgrade(self);
        let task = self.runtime.spawn(relay::run(
            url,
            self.identity.clone(),
            wishes,
            self.relay_status.clone(),
            move |link| {
                if let Some(inner) = weak.upgrade() {
                    let role = if link.initiator {
                        Role::Initiator(link.peer)
                    } else {
                        Role::Responder
                    };
                    inner.spawn_session(Route::Relay, link.link, role);
                }
            },
        ));
        *current = Some(task.abort_handle());
    }

    /// Called by the clipboard worker for every new local copy.
    fn local_copy(&self, content: Content, requested: bool) {
        let settings = self.settings();
        if !requested && !(settings.auto_send && settings.allows(content.kind())) {
            return;
        }
        if let Err(error) = self.dispatch(content) {
            tracing::warn!(%error, "cannot send local copy");
        }
    }

    fn dispatch(&self, content: Content) -> Result<()> {
        let id = new_item_id()?;
        self.record(id, &content, None);
        let item = Arc::new(OutgoingItem {
            id,
            encoded: content.encode(),
        });
        let targets: Vec<_> = self
            .peers
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .filter(|(_, peer)| peer.sync_enabled)
            .map(|(id, _)| *id)
            .collect();
        for peer in targets {
            let pending = Pending {
                item: item.clone(),
                since: Instant::now(),
            };
            lock(&self.pending).insert(peer, pending);
            self.send_pending(peer);
        }
        Ok(())
    }

    /// Sends the newest undelivered item over the best route. It stays pending
    /// until the peer confirms it.
    fn send_pending(&self, peer: DeviceId) {
        let item = {
            let mut pending = lock(&self.pending);
            match pending.get(&peer) {
                Some(p) if p.since.elapsed() < PENDING_LIFETIME => p.item.clone(),
                Some(_) => {
                    pending.remove(&peer);
                    return;
                }
                None => return,
            }
        };
        let sessions = lock(&self.sessions);
        for route in [Route::Lan, Route::Relay] {
            if let Some(session) = sessions.get(&(peer, route))
                && session
                    .outbox
                    .try_send(Outgoing::Item(item.clone()))
                    .is_ok()
            {
                return;
            }
        }
    }

    fn receive(&self, peer: DeviceId, id: ItemId, content: Content) {
        {
            let mut seen = lock(&self.seen);
            if seen.contains(&id) {
                return;
            }
            seen.push_back(id);
            if seen.len() > SEEN_ITEMS {
                seen.pop_front();
            }
        }
        let settings = self.settings();
        let Some((name, enabled)) = self.peer(peer, |p| (p.name.clone(), p.sync_enabled)) else {
            return;
        };
        if !enabled || content.is_empty() || !settings.allows(content.kind()) {
            return;
        }
        if content.size() > settings.max_item_bytes() {
            self.emit(Event::ItemTooLarge);
            return;
        }
        let kind = content.kind();
        self.record(id, &content, Some(name.clone()));
        *lock(&self.latest) = Some((hex::encode(id), content.clone()));
        if settings.auto_apply {
            self.clipboard.write(content);
        }
        self.emit(Event::ItemReceived {
            id: hex::encode(id),
            from: name,
            kind,
        });
    }

    fn record(&self, id: ItemId, content: &Content, source: Option<String>) {
        let settings = self.settings();
        if !settings.history_enabled {
            return;
        }
        let result =
            lock(&self.store).add_history(id, content, now_ms(), source, settings.history_items);
        match result {
            Ok(()) => self.emit(Event::HistoryChanged),
            Err(error) => tracing::warn!(%error, "cannot write history"),
        }
    }

    fn next_session_id(&self) -> u64 {
        self.next_session.fetch_add(1, Ordering::Relaxed)
    }
}
