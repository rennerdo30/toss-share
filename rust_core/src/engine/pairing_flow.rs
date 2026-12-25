//! Finding the other device for a pairing code and running the handshake.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc;
use tokio::task::AbortHandle;
use tokio::time::{Instant, sleep, timeout, timeout_at};
use toss_relay_protocol::RoomError;

use super::{Event, Inner, lock};
use crate::error::{Error, Result};
use crate::lan::{self, Opening};
use crate::link::Link;
use crate::pairing::{self, Code, Introduction, Invitation, Paired, PairingError};
use crate::relay::{RoomEvent, RoomRequest};
use crate::time::now_ms;

const CODE_LIFETIME: Duration = Duration::from_secs(5 * 60);
/// Wrong guesses allowed per code.
const MAX_ATTEMPTS: u32 = 3;
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(15);
const LAN_SEARCH: Duration = Duration::from_secs(4);
const LAN_SEARCH_WITHOUT_RELAY: Duration = Duration::from_secs(12);
const RELAY_SEARCH: Duration = Duration::from_secs(20);
const SEARCH_INTERVAL: Duration = Duration::from_millis(250);
const LINK_BUFFER: usize = 4;

/// Shown to the user by the device that starts pairing.
#[derive(Clone)]
pub struct PairingOffer {
    /// For typing, like `ABCD-EFGH`.
    pub code: String,
    /// For a QR code. Includes hints that make pairing work across networks.
    pub uri: String,
    pub expires_ms: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairingFailure {
    Expired,
    TooManyAttempts,
}

pub struct ActivePairing {
    room: String,
    links: mpsc::Sender<Link>,
    task: AbortHandle,
}

impl Inner {
    fn introduction(&self) -> Introduction {
        let settings = self.settings();
        Introduction {
            signing_key: self.identity.signing_public(),
            name: settings.device_name,
            platform: self.config.platform.clone(),
            relay: settings.relay_url,
        }
    }

    pub(super) fn start_pairing(self: &Arc<Self>) -> Result<PairingOffer> {
        self.cancel_pairing();
        let code = Code::generate()?;
        let ip = if self.listen.ip().is_unspecified() {
            lan::local_address()
        } else {
            Some(self.listen.ip())
        };
        let invitation = Invitation {
            code: code.clone(),
            relay: self.settings().relay_url,
            address: ip.map(|ip| SocketAddr::new(ip, self.listen.port())),
        };
        let offer = PairingOffer {
            code: code.display(),
            uri: invitation.to_uri(),
            expires_ms: now_ms() + CODE_LIFETIME.as_millis() as i64,
        };

        if let Some(discovery) = &self.discovery {
            discovery.announce(Some(code.room()))?;
        }
        let (links, links_rx) = mpsc::channel(LINK_BUFFER);
        let (events, events_rx) = mpsc::channel(LINK_BUFFER);
        self.room.send_replace(Some(RoomRequest {
            room: code.room().to_owned(),
            host: true,
            events,
        }));
        let room = code.room().to_owned();
        let inner = self.clone();
        // Holding the lock keeps the task from finishing before it is stored.
        let mut active = lock(&self.pairing);
        let task = self.runtime.spawn(async move {
            let result = inner.host_pairing(&code, links_rx, events_rx).await;
            inner.stop_announcing();
            lock(&inner.pairing).take();
            if let Err(failure) = result {
                inner.emit(Event::PairingFailed(failure));
            }
        });
        *active = Some(ActivePairing {
            room,
            links,
            task: task.abort_handle(),
        });
        Ok(offer)
    }

    pub(super) fn cancel_pairing(&self) {
        if let Some(active) = lock(&self.pairing).take() {
            active.task.abort();
            self.stop_announcing();
        }
    }

    fn stop_announcing(&self) {
        self.room.send_replace(None);
        if let Some(discovery) = &self.discovery
            && let Err(error) = discovery.announce(None)
        {
            tracing::warn!(%error, "cannot update the local announcement");
        }
    }

    /// Hands a local connection to the pairing in progress, if it matches.
    pub(super) fn offer_pairing_link(&self, room: &str, link: Link) {
        if let Some(active) = &*lock(&self.pairing)
            && active.room == room
        {
            let _ = active.links.try_send(link);
        }
    }

    async fn host_pairing(
        self: &Arc<Self>,
        code: &Code,
        mut links: mpsc::Receiver<Link>,
        mut events: mpsc::Receiver<RoomEvent>,
    ) -> Result<(), PairingFailure> {
        let deadline = Instant::now() + CODE_LIFETIME;
        let mut attempts = 0;
        loop {
            let next = async {
                loop {
                    tokio::select! {
                        Some(link) = links.recv() => return link,
                        Some(event) = events.recv() => match event {
                            RoomEvent::Joined(link) => return link,
                            RoomEvent::Failed(error) => {
                                tracing::warn!(%error, "relay cannot host this pairing");
                            }
                        },
                        else => std::future::pending().await,
                    }
                }
            };
            let link = timeout_at(deadline, next)
                .await
                .map_err(|_| PairingFailure::Expired)?;
            let intro = self.introduction();
            let handshake = pairing::host(&self.identity, code, &intro, link);
            let result = match timeout(HANDSHAKE_TIMEOUT, handshake).await {
                Ok(result) => result,
                Err(_) => Err(Error::Timeout),
            };
            match result.and_then(|paired| self.finish_pairing(paired, None)) {
                Ok(_) => return Ok(()),
                Err(Error::Pairing(PairingError::WrongCode)) => {
                    attempts += 1;
                    if attempts >= MAX_ATTEMPTS {
                        return Err(PairingFailure::TooManyAttempts);
                    }
                }
                // Broken connections reveal nothing about the code.
                Err(error) => tracing::debug!(%error, "pairing attempt failed"),
            }
        }
    }

    pub(super) async fn join_pairing(self: &Arc<Self>, input: &str) -> Result<String> {
        let invitation = Invitation::parse(input)?;
        self.cancel_pairing();
        let result = self.find_and_join(&invitation).await;
        // Leaves the relay room in every case.
        self.room.send_replace(None);
        result
    }

    async fn find_and_join(self: &Arc<Self>, invitation: &Invitation) -> Result<String> {
        let has_relay = self.settings().relay_url.is_some() || invitation.relay.is_some();
        let search = if has_relay {
            LAN_SEARCH
        } else {
            LAN_SEARCH_WITHOUT_RELAY
        };
        match self.join_locally(invitation, search).await {
            Err(Error::Pairing(PairingError::NotFound)) if has_relay => {}
            result => return result,
        }

        let borrowed_relay = self.settings().relay_url.is_none();
        if borrowed_relay {
            self.set_relay(invitation.relay.clone())?;
        }
        let result = self.join_over_relay(&invitation.code).await;
        if borrowed_relay && result.is_err() {
            self.set_relay(None)?;
        }
        result
    }

    fn set_relay(self: &Arc<Self>, relay_url: Option<String>) -> Result<()> {
        let mut settings = self.settings();
        settings.relay_url = relay_url;
        self.update_settings(settings)
    }

    async fn join_locally(
        self: &Arc<Self>,
        invitation: &Invitation,
        search: Duration,
    ) -> Result<String> {
        let room = invitation.code.room();
        let opening = Opening::Pairing {
            room: room.to_owned(),
        };
        let deadline = Instant::now() + search;
        while Instant::now() < deadline {
            let mut addresses = match &self.discovery {
                Some(discovery) => discovery.find_room(room),
                None => Vec::new(),
            };
            addresses.extend(invitation.address);
            for address in addresses {
                let Ok(link) = lan::dial(&[address], &opening).await else {
                    continue;
                };
                match self.join(&invitation.code, link, Some(address)).await {
                    Err(Error::Closed | Error::Timeout) => {}
                    result => return result,
                }
            }
            sleep(SEARCH_INTERVAL).await;
        }
        Err(PairingError::NotFound.into())
    }

    async fn join_over_relay(self: &Arc<Self>, code: &Code) -> Result<String> {
        let (events, mut events_rx) = mpsc::channel(LINK_BUFFER);
        self.room.send_replace(Some(RoomRequest {
            room: code.room().to_owned(),
            host: false,
            events,
        }));
        match timeout(RELAY_SEARCH, events_rx.recv()).await {
            Ok(Some(RoomEvent::Joined(link))) => self.join(code, link, None).await,
            Ok(Some(RoomEvent::Failed(RoomError::RateLimited))) => {
                Err(PairingError::TooManyAttempts.into())
            }
            _ => Err(PairingError::NotFound.into()),
        }
    }

    async fn join(
        self: &Arc<Self>,
        code: &Code,
        link: Link,
        address: Option<SocketAddr>,
    ) -> Result<String> {
        let intro = self.introduction();
        let paired = timeout(
            HANDSHAKE_TIMEOUT,
            pairing::join(&self.identity, code, &intro, link),
        )
        .await??;
        self.finish_pairing(paired, address)
    }

    fn finish_pairing(
        self: &Arc<Self>,
        paired: Paired,
        address: Option<SocketAddr>,
    ) -> Result<String> {
        let Paired { peer, relay } = paired;
        let name = peer.name.clone();
        if let Some(address) = address {
            lock(&self.known_addresses).insert(peer.id(), address);
        }
        self.add_peer(peer)?;
        // Two devices can only meet on a relay they share.
        if relay.is_some() && self.settings().relay_url.is_none() {
            self.set_relay(relay)?;
        }
        self.emit(Event::Paired { name: name.clone() });
        Ok(name)
    }
}
