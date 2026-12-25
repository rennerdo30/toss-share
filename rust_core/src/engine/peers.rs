//! Paired devices and the sessions with them.

use std::collections::hash_map::Entry;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::{mpsc, oneshot};
use tokio::time::{sleep, timeout};
use toss_relay_protocol::DeviceId;

use super::{Event, Inner, Route, SessionHandle, lock};
use crate::error::{Error, Result};
use crate::lan::{self, Opening};
use crate::link::Link;
use crate::noise::{self, Channel};
use crate::session::{self, Hello, Incoming, OUTBOX, Outgoing};
use crate::settings::clean_name;
use crate::store::Peer;
use crate::time::now_ms;

const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
const DIAL_INTERVAL: Duration = Duration::from_secs(3);
/// Lets the goodbye reach an unpaired device before its route disappears.
const FAREWELL_DELAY: Duration = Duration::from_millis(500);

pub enum Role {
    Initiator(DeviceId),
    Responder,
}

impl Inner {
    pub(super) fn peer<T>(&self, id: DeviceId, get: impl FnOnce(&Peer) -> T) -> Option<T> {
        self.peers
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(&id)
            .map(get)
    }

    fn peer_by_noise_key(&self, key: &[u8; 32]) -> Option<DeviceId> {
        self.peers
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .find(|(_, peer)| peer.noise_key == *key)
            .map(|(id, _)| *id)
    }

    pub(super) fn route_to(&self, peer: DeviceId) -> Option<Route> {
        let sessions = lock(&self.sessions);
        [Route::Lan, Route::Relay]
            .into_iter()
            .find(|route| sessions.contains_key(&(peer, *route)))
    }

    pub(super) fn add_peer(&self, peer: Peer) -> Result<()> {
        lock(&self.store).save_peer(&peer)?;
        self.peers
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .insert(peer.id(), peer);
        self.publish_watched();
        self.emit(Event::StateChanged);
        Ok(())
    }

    pub(super) fn update_peer(&self, id: DeviceId, change: impl FnOnce(&mut Peer)) -> Result<()> {
        let updated = {
            let mut peers = self.peers.write().unwrap_or_else(|e| e.into_inner());
            let peer = peers.get_mut(&id).ok_or(Error::NotFound)?;
            change(peer);
            peer.clone()
        };
        lock(&self.store).save_peer(&updated)?;
        self.emit(Event::StateChanged);
        Ok(())
    }

    pub(super) fn remove_peer(self: &Arc<Self>, id: DeviceId, say_goodbye: bool) -> Result<()> {
        lock(&self.store).remove_peer(id)?;
        self.peers
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&id);
        lock(&self.pending).remove(&id);
        lock(&self.known_addresses).remove(&id);
        if say_goodbye {
            for route in [Route::Lan, Route::Relay] {
                if let Some(session) = lock(&self.sessions).get(&(id, route)) {
                    let _ = session.outbox.try_send(Outgoing::Unpair);
                }
            }
        }
        let inner = self.clone();
        self.runtime.spawn(async move {
            sleep(FAREWELL_DELAY).await;
            if inner.peer(id, |_| ()).is_none() {
                lock(&inner.sessions).retain(|(peer, _), _| *peer != id);
            }
            inner.publish_watched();
        });
        self.emit(Event::StateChanged);
        Ok(())
    }

    fn publish_watched(&self) {
        let peers = self.peers.read().unwrap_or_else(|e| e.into_inner());
        self.watched.send_replace(peers.keys().copied().collect());
    }

    /// Connects to every paired device that is visible on the local network.
    pub(super) fn spawn_dialer(self: &Arc<Self>) {
        let weak = Arc::downgrade(self);
        let discovery = self.discovery.clone();
        let task = tokio::spawn(async move {
            loop {
                let Some(inner) = weak.upgrade() else { return };
                inner.dial_visible_peers();
                drop(inner);
                match &discovery {
                    Some(discovery) => {
                        let _ = timeout(DIAL_INTERVAL, discovery.changed.notified()).await;
                    }
                    None => sleep(DIAL_INTERVAL).await,
                }
            }
        });
        self.track(task.abort_handle());
    }

    fn dial_visible_peers(self: &Arc<Self>) {
        let peers: Vec<_> = self
            .peers
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .keys()
            .copied()
            .collect();
        for peer in peers {
            if lock(&self.sessions).contains_key(&(peer, Route::Lan)) {
                continue;
            }
            let mut addresses = match &self.discovery {
                Some(discovery) => discovery.find_device(peer),
                None => Vec::new(),
            };
            addresses.extend(lock(&self.known_addresses).get(&peer));
            if addresses.is_empty() || !lock(&self.dialing).insert(peer) {
                continue;
            }
            let inner = self.clone();
            tokio::spawn(async move {
                let result = match lan::dial(&addresses, &Opening::Session).await {
                    Ok(link) => {
                        inner
                            .run_session(Route::Lan, link, Role::Initiator(peer))
                            .await
                    }
                    Err(error) => Err(error),
                };
                lock(&inner.dialing).remove(&peer);
                tracing::debug!(?peer, error = ?result.err(), "outgoing connection ended");
            });
        }
    }

    pub(super) fn spawn_session(self: &Arc<Self>, route: Route, link: Link, role: Role) {
        let inner = self.clone();
        self.runtime.spawn(async move {
            if let Err(error) = inner.run_session(route, link, role).await {
                tracing::debug!(%error, ?route, "session ended");
            }
        });
    }

    async fn run_session(self: &Arc<Self>, route: Route, link: Link, role: Role) -> Result<()> {
        let initiated_here = matches!(role, Role::Initiator(_));
        let (peer, channel, hello) =
            timeout(HANDSHAKE_TIMEOUT, self.handshake(link, role)).await??;

        let (alive, mut killed) = oneshot::channel();
        let (outbox, outbox_rx) = mpsc::channel(OUTBOX);
        let id = self.next_session_id();
        let handle = SessionHandle {
            id,
            initiated_here,
            outbox,
            _alive: alive,
        };
        if !self.register(peer, route, handle) {
            return Ok(());
        }
        tracing::info!(?peer, ?route, "connected");
        self.greeted(peer, hello);
        self.send_pending(peer);

        let max_item = || self.settings().max_item_bytes();
        let result = tokio::select! {
            result = session::run(channel, outbox_rx, max_item, |m| self.incoming(peer, m)) => result,
            _ = &mut killed => Ok(()),
        };

        let was_current = {
            let mut sessions = lock(&self.sessions);
            match sessions.entry((peer, route)) {
                Entry::Occupied(entry) if entry.get().id == id => {
                    entry.remove();
                    true
                }
                _ => false,
            }
        };
        if was_current {
            tracing::info!(?peer, ?route, "disconnected");
            // Not an error if the device was unpaired in the meantime.
            let _ = self.update_peer(peer, |p| p.last_seen_ms = Some(now_ms()));
            self.emit(Event::StateChanged);
            // Whatever was under way may still go out over another route.
            self.send_pending(peer);
        }
        result
    }

    async fn handshake(&self, link: Link, role: Role) -> Result<(DeviceId, Channel, Hello)> {
        let (peer, mut channel) = match role {
            Role::Initiator(peer) => {
                let key = self.peer(peer, |p| p.noise_key).ok_or(Error::NotFound)?;
                (peer, noise::connect(&self.identity, &key, link).await?)
            }
            Role::Responder => {
                let trusted = |key: &[u8; 32]| self.peer_by_noise_key(key).is_some();
                let (key, channel) = noise::accept(&self.identity, link, trusted).await?;
                (
                    self.peer_by_noise_key(&key).ok_or(Error::NotFound)?,
                    channel,
                )
            }
        };
        let hello = session::greet(&mut channel, self.hello()).await?;
        Ok((peer, channel, hello))
    }

    /// Keeps one session per peer and route. When both sides connect at the
    /// same time, both keep the one started by the smaller device ID.
    fn register(&self, peer: DeviceId, route: Route, handle: SessionHandle) -> bool {
        if self.peer(peer, |_| ()).is_none() {
            return false;
        }
        let smaller_here = self.identity.id() < peer;
        let preferred = |session: &SessionHandle| session.initiated_here == smaller_here;
        let mut sessions = lock(&self.sessions);
        if sessions
            .get(&(peer, route))
            .is_some_and(|existing| preferred(existing) && !preferred(&handle))
        {
            return false;
        }
        sessions.insert((peer, route), handle);
        true
    }

    fn greeted(&self, peer: DeviceId, hello: Hello) {
        let _ = self.update_peer(peer, |p| {
            p.name = clean_name(&hello.name);
            p.last_seen_ms = Some(now_ms());
        });
    }

    fn incoming(self: &Arc<Self>, peer: DeviceId, message: Incoming) {
        match message {
            Incoming::Hello(hello) => self.greeted(peer, hello),
            Incoming::Item { id, content } => self.receive(peer, id, content),
            Incoming::TooLarge => self.emit(Event::ItemTooLarge),
            Incoming::Delivered(id) => {
                let mut pending = lock(&self.pending);
                if pending.get(&peer).is_some_and(|p| p.item.id == id) {
                    pending.remove(&peer);
                    drop(pending);
                    if let Some(to) = self.peer(peer, |p| p.name.clone()) {
                        self.emit(Event::ItemDelivered { to });
                    }
                }
            }
            Incoming::Unpaired => {
                if let Err(error) = self.remove_peer(peer, false) {
                    tracing::warn!(%error, "cannot remove device");
                }
            }
        }
    }
}
