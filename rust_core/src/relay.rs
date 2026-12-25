//! Relay client: keeps one WebSocket open and presents each peer as a [`Link`].

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use futures_util::stream::{SplitSink, SplitStream};
use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio::sync::{mpsc, watch};
use tokio::time::{Instant, sleep, timeout};
use tokio_tungstenite::tungstenite::{Message, protocol::WebSocketConfig};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async_with_config};
use toss_relay_protocol::{
    ClientMessage, DeviceId, MAX_MESSAGE, RoomError, ServerMessage, WS_PATH, decode, encode,
};
use url::Url;

use crate::error::{Error, Result};
use crate::identity::Identity;
use crate::link::{Frame, Link};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const WRITE_TIMEOUT: Duration = Duration::from_secs(20);
/// The relay pings every 20 seconds, so this much silence means it is gone.
const IDLE_TIMEOUT: Duration = Duration::from_secs(50);
const MIN_BACKOFF: Duration = Duration::from_secs(1);
const MAX_BACKOFF: Duration = Duration::from_secs(60);
/// A connection that lasted this long resets the backoff.
const STABLE_AFTER: Duration = Duration::from_secs(30);
/// Pause before replacing a link that ended while the peer is still online.
const REOPEN_DELAY: Duration = Duration::from_secs(3);
/// Longest wait for a session to take a frame before its link is dropped.
const DELIVER_TIMEOUT: Duration = Duration::from_secs(10);
const OUTBOUND_BUFFER: usize = 16;
const STREAM_ID_LEN: usize = 8;

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;
/// Distinguishes successive links to the same peer.
type StreamId = [u8; STREAM_ID_LEN];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelayStatus {
    /// No relay is configured.
    Disabled,
    Connecting,
    Connected,
}

#[derive(Debug)]
pub enum RoomEvent {
    Joined(Link),
    Failed(RoomError),
}

#[derive(Clone)]
pub struct RoomRequest {
    pub room: String,
    /// Open the room rather than join it.
    pub host: bool,
    pub events: mpsc::Sender<RoomEvent>,
}

pub struct PeerLink {
    pub peer: DeviceId,
    pub link: Link,
    /// This side starts the handshake.
    pub initiator: bool,
}

/// What the rest of the engine wants from the relay.
pub struct Wishes {
    pub peers: watch::Receiver<Vec<DeviceId>>,
    pub room: watch::Receiver<Option<RoomRequest>>,
}

/// Connects and reconnects forever. Drop the future to stop.
pub async fn run(
    url: Url,
    identity: Arc<Identity>,
    mut wishes: Wishes,
    status: watch::Sender<RelayStatus>,
    on_link: impl Fn(PeerLink),
) {
    let mut backoff = MIN_BACKOFF;
    loop {
        status.send_replace(RelayStatus::Connecting);
        let started = Instant::now();
        match timeout(CONNECT_TIMEOUT, connect(&url, &identity)).await {
            Ok(Ok(socket)) => {
                tracing::info!("relay connected");
                status.send_replace(RelayStatus::Connected);
                let result = Connection::new(&identity, &on_link)
                    .run(socket, &mut wishes)
                    .await;
                tracing::info!(reason = ?result.err(), "relay disconnected");
            }
            Ok(Err(error)) => tracing::debug!(%error, "relay connection failed"),
            Err(_) => tracing::debug!("relay connection timed out"),
        }
        status.send_replace(RelayStatus::Connecting);
        if started.elapsed() > STABLE_AFTER {
            backoff = MIN_BACKOFF;
        }
        sleep(with_jitter(backoff)).await;
        backoff = (backoff * 2).min(MAX_BACKOFF);
    }
}

/// Spreads reconnects out after a relay restart.
fn with_jitter(delay: Duration) -> Duration {
    let mut byte = [0u8; 1];
    let _ = getrandom::fill(&mut byte);
    delay.mul_f64(0.75 + f64::from(byte[0]) / 512.0)
}

fn network(error: impl std::fmt::Display) -> Error {
    Error::Network(error.to_string())
}

fn endpoint(base: &Url) -> Url {
    let mut url = base.clone();
    let path = format!("{}{WS_PATH}", base.path().trim_end_matches('/'));
    url.set_path(&path);
    url
}

async fn connect(url: &Url, identity: &Identity) -> Result<Socket> {
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_MESSAGE))
        .max_frame_size(Some(MAX_MESSAGE));
    let (mut socket, _) = connect_async_with_config(endpoint(url).as_str(), Some(config), true)
        .await
        .map_err(network)?;
    let ServerMessage::Challenge { nonce } = receive(&mut socket).await? else {
        return Err(Error::Network("unexpected relay greeting".into()));
    };
    let answer = encode(&identity.answer_relay_challenge(&nonce));
    socket
        .send(Message::Binary(answer.into()))
        .await
        .map_err(network)?;
    match receive(&mut socket).await? {
        ServerMessage::Ready => Ok(socket),
        _ => Err(Error::Network("relay refused the connection".into())),
    }
}

async fn receive(
    stream: &mut (impl StreamExt<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin),
) -> Result<ServerMessage> {
    loop {
        let message = timeout(IDLE_TIMEOUT, stream.next())
            .await?
            .ok_or(Error::Closed)?
            .map_err(network)?;
        match message {
            Message::Binary(bytes) => return decode(&bytes).map_err(network),
            Message::Ping(_) | Message::Pong(_) => {}
            _ => return Err(Error::Closed),
        }
    }
}

async fn write_loop(
    mut sink: SplitSink<Socket, Message>,
    mut queue: mpsc::Receiver<ClientMessage>,
) -> Result<()> {
    while let Some(message) = queue.recv().await {
        let message = Message::Binary(encode(&message).into());
        timeout(WRITE_TIMEOUT, sink.send(message))
            .await?
            .map_err(network)?;
    }
    Ok(())
}

struct ActiveLink {
    stream: StreamId,
    tx: mpsc::Sender<Frame>,
}

/// A link's session is over.
struct Ended {
    peer: DeviceId,
    stream: StreamId,
}

struct Connection<'a, F> {
    identity: &'a Identity,
    on_link: &'a F,
    outbound: mpsc::Sender<ClientMessage>,
    queue: Option<mpsc::Receiver<ClientMessage>>,
    ended: mpsc::UnboundedSender<Ended>,
    ended_rx: Option<mpsc::UnboundedReceiver<Ended>>,
    online: HashSet<DeviceId>,
    links: HashMap<DeviceId, ActiveLink>,
    room: Option<mpsc::Sender<Frame>>,
}

impl<'a, F: Fn(PeerLink)> Connection<'a, F> {
    fn new(identity: &'a Identity, on_link: &'a F) -> Self {
        let (outbound, queue) = mpsc::channel(OUTBOUND_BUFFER);
        let (ended, ended_rx) = mpsc::unbounded_channel();
        Self {
            identity,
            on_link,
            outbound,
            queue: Some(queue),
            ended,
            ended_rx: Some(ended_rx),
            online: HashSet::new(),
            links: HashMap::new(),
            room: None,
        }
    }

    async fn run(mut self, socket: Socket, wishes: &mut Wishes) -> Result<()> {
        let (sink, stream) = socket.split();
        let queue = self.queue.take().expect("run is called once");
        tokio::select! {
            result = write_loop(sink, queue) => result,
            result = self.pump(stream, wishes) => result,
        }
    }

    async fn pump(&mut self, stream: SplitStream<Socket>, wishes: &mut Wishes) -> Result<()> {
        let mut ended = self.ended_rx.take().expect("run is called once");
        // Reading happens in its own future, so that a cancelled select branch
        // can never lose a partially received message.
        let (incoming_tx, mut incoming) = mpsc::channel(OUTBOUND_BUFFER);
        let read = async move {
            let mut stream = stream;
            loop {
                let message = receive(&mut stream).await;
                let failed = message.is_err();
                if incoming_tx.send(message).await.is_err() || failed {
                    std::future::pending::<()>().await;
                }
            }
        };
        tokio::pin!(read);

        let peers = wishes.peers.borrow_and_update().clone();
        self.send(ClientMessage::Watch { peers }).await?;
        let request = wishes.room.borrow_and_update().clone();
        self.request_room(request.as_ref()).await?;
        loop {
            tokio::select! {
                () = &mut read => {}
                message = incoming.recv() => {
                    self.handle(message.ok_or(Error::Closed)??, &wishes.room).await?;
                }
                Some(Ended { peer, stream }) = ended.recv() => {
                    let replaced = self.links.get(&peer).is_some_and(|l| l.stream != stream);
                    if !replaced {
                        self.links.remove(&peer);
                        if self.online.contains(&peer) {
                            self.open(peer)?;
                        }
                    }
                }
                changed = wishes.peers.changed() => {
                    changed.map_err(|_| Error::Closed)?;
                    let peers = wishes.peers.borrow_and_update().clone();
                    self.links.retain(|peer, _| peers.contains(peer));
                    self.online.retain(|peer| peers.contains(peer));
                    self.send(ClientMessage::Watch { peers }).await?;
                }
                changed = wishes.room.changed() => {
                    changed.map_err(|_| Error::Closed)?;
                    self.room = None;
                    let request = wishes.room.borrow_and_update().clone();
                    if request.is_none() {
                        self.send(ClientMessage::LeaveRoom).await?;
                    }
                    self.request_room(request.as_ref()).await?;
                }
            }
        }
    }

    async fn send(&self, message: ClientMessage) -> Result<()> {
        self.outbound.send(message).await.map_err(|_| Error::Closed)
    }

    async fn request_room(&self, request: Option<&RoomRequest>) -> Result<()> {
        let Some(RoomRequest { room, host, .. }) = request else {
            return Ok(());
        };
        let room = room.clone();
        self.send(if *host {
            ClientMessage::OpenRoom { room }
        } else {
            ClientMessage::JoinRoom { room }
        })
        .await
    }

    async fn handle(
        &mut self,
        message: ServerMessage,
        room: &watch::Receiver<Option<RoomRequest>>,
    ) -> Result<()> {
        let notify = |event| {
            if let Some(request) = &*room.borrow() {
                let _ = request.events.try_send(event);
            }
        };
        match message {
            ServerMessage::Presence { device, online } => {
                self.links.remove(&device);
                if online {
                    self.online.insert(device);
                    self.open(device)?;
                } else {
                    self.online.remove(&device);
                }
            }
            ServerMessage::Deliver { from, payload } => self.deliver(from, payload).await?,
            ServerMessage::RoomJoined => {
                let link = self.room_link();
                notify(RoomEvent::Joined(link));
            }
            ServerMessage::RoomMessage { payload } => {
                if let Some(tx) = &self.room {
                    let _ = tx.try_send(payload);
                }
            }
            ServerMessage::RoomPeerLeft => self.room = None,
            ServerMessage::RoomError { reason } => notify(RoomEvent::Failed(reason)),
            ServerMessage::RoomOpened => {}
            ServerMessage::Challenge { .. } | ServerMessage::Ready => {
                return Err(Error::Network("unexpected relay message".into()));
            }
        }
        Ok(())
    }

    /// Of two devices, the one with the smaller ID opens the link.
    fn open(&mut self, peer: DeviceId) -> Result<()> {
        if self.identity.id() < peer {
            let mut stream = StreamId::default();
            getrandom::fill(&mut stream)?;
            let link = self.link(peer, stream);
            (self.on_link)(PeerLink {
                peer,
                link,
                initiator: true,
            });
        }
        Ok(())
    }

    async fn deliver(&mut self, from: DeviceId, payload: Vec<u8>) -> Result<()> {
        let Some((stream, frame)) = payload.split_first_chunk::<STREAM_ID_LEN>() else {
            return Ok(());
        };
        let known = self.links.get(&from).is_some_and(|l| l.stream == *stream);
        if !known {
            if self.identity.id() < from {
                return Ok(()); // Leftover of a link this side already replaced.
            }
            let link = self.link(from, *stream);
            (self.on_link)(PeerLink {
                peer: from,
                link,
                initiator: false,
            });
        }
        let tx = self.links[&from].tx.clone();
        if tx
            .send_timeout(frame.to_vec(), DELIVER_TIMEOUT)
            .await
            .is_err()
        {
            // A gap would break decryption anyway.
            self.links.remove(&from);
        }
        Ok(())
    }

    fn link(&mut self, peer: DeviceId, stream: StreamId) -> Link {
        let (ours, mut theirs) = Link::pair();
        let active = ActiveLink {
            stream,
            tx: theirs.tx,
        };
        self.links.insert(peer, active);
        let (outbound, ended) = (self.outbound.clone(), self.ended.clone());
        tokio::spawn(async move {
            while let Some(frame) = theirs.rx.recv().await {
                let payload = [stream.as_slice(), &frame].concat();
                let message = ClientMessage::Send { to: peer, payload };
                if outbound.send(message).await.is_err() {
                    return;
                }
            }
            sleep(REOPEN_DELAY).await;
            let _ = ended.send(Ended { peer, stream });
        });
        ours
    }

    fn room_link(&mut self) -> Link {
        let (ours, mut theirs) = Link::pair();
        self.room = Some(theirs.tx);
        let outbound = self.outbound.clone();
        tokio::spawn(async move {
            while let Some(payload) = theirs.rx.recv().await {
                let message = ClientMessage::RoomSend { payload };
                if outbound.send(message).await.is_err() {
                    return;
                }
            }
        });
        ours
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoint_keeps_a_base_path() {
        for (base, expected) in [
            ("wss://a.example", "wss://a.example/v2/ws"),
            ("wss://a.example/toss/", "wss://a.example/toss/v2/ws"),
        ] {
            assert_eq!(endpoint(&base.parse().unwrap()).as_str(), expected);
        }
    }

    #[test]
    fn jitter_stays_near_the_delay() {
        for _ in 0..100 {
            let delay = with_jitter(Duration::from_secs(4));
            assert!((3..=5).contains(&delay.as_secs()), "{delay:?}");
        }
    }
}
