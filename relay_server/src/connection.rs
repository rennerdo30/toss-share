//! Lifecycle of one client WebSocket.

use std::time::Duration;

use axum::body::Bytes;
use axum::extract::ws::{Message, WebSocket};
use futures_util::stream::{SplitSink, SplitStream};
use futures_util::{SinkExt, StreamExt};
use tokio::sync::mpsc;
use tokio::time::{interval, sleep, timeout};
use toss_relay_protocol::{
    ClientMessage, DeviceId, MAX_PAYLOAD, MAX_WATCHED, RoomError, ServerMessage, decode, encode,
    is_valid_room, verify_challenge,
};

use crate::Relay;
use crate::hub::{ConnectionId, Outbound};
use crate::limits::TokenBucket;

const AUTH_TIMEOUT: Duration = Duration::from_secs(10);
/// A client that accepts no data for this long is considered dead.
const WRITE_TIMEOUT: Duration = Duration::from_secs(15);
const PING_INTERVAL: Duration = Duration::from_secs(20);
const IDLE_TIMEOUT: Duration = Duration::from_secs(60);
/// Messages buffered per client. Senders wait once this is full.
const OUTBOUND_BUFFER: usize = 64;
/// Joining rooms is what a code guesser would do, so it is limited tightly.
const ROOM_JOIN_BURST: f64 = 10.0;
const ROOM_JOINS_PER_SECOND: f64 = 0.1;
const BURST_SECONDS: f64 = 2.0;

pub async fn run(socket: WebSocket, relay: &Relay) {
    let mut closing = relay.closing.clone();
    tokio::select! {
        () = serve_client(socket, relay) => {}
        // Fails once the server is gone.
        _ = closing.changed() => {}
    }
}

/// Unregisters the client however its connection ends.
struct Registration<'a> {
    relay: &'a Relay,
    device: DeviceId,
    connection: ConnectionId,
}

impl Drop for Registration<'_> {
    fn drop(&mut self) {
        self.relay.hub.disconnect(self.device, self.connection);
        tracing::debug!(device = ?self.device, "disconnected");
    }
}

async fn serve_client(socket: WebSocket, relay: &Relay) {
    let (mut sink, mut stream) = socket.split();
    let Ok(Some(device)) = timeout(AUTH_TIMEOUT, authenticate(&mut sink, &mut stream)).await else {
        tracing::debug!("client failed to authenticate");
        return;
    };

    let (outbound, queue) = mpsc::channel(OUTBOUND_BUFFER);
    // Queued before registering, so it always precedes presence updates.
    let _ = outbound.try_send(ServerMessage::Ready);
    // The hub holds the only strong sender: when a newer connection replaces
    // this one, the queue closes and this socket ends.
    let replies = outbound.downgrade();
    let Some(connection) = relay.hub.connect(device, outbound) else {
        tracing::warn!("rejecting client: relay is full");
        return;
    };
    let _registration = Registration {
        relay,
        device,
        connection,
    };
    tracing::debug!(?device, "connected");
    tokio::select! {
        () = write_loop(sink, queue) => {}
        () = read_loop(&mut stream, relay, device, &replies) => {}
    }
}

async fn authenticate(
    sink: &mut SplitSink<WebSocket, Message>,
    stream: &mut SplitStream<WebSocket>,
) -> Option<DeviceId> {
    let mut nonce = [0u8; 32];
    getrandom::fill(&mut nonce).ok()?;
    let challenge = encode(&ServerMessage::Challenge { nonce });
    sink.send(Message::Binary(challenge.into())).await.ok()?;

    let Some(Ok(Message::Binary(bytes))) = stream.next().await else {
        return None;
    };
    match decode(&bytes).ok()? {
        ClientMessage::Authenticate {
            signing_key,
            noise_key,
            signature,
        } => verify_challenge(&nonce, &signing_key, &noise_key, &signature).ok(),
        _ => None,
    }
}

async fn write_loop(
    mut sink: SplitSink<WebSocket, Message>,
    mut queue: mpsc::Receiver<ServerMessage>,
) {
    let mut ping = interval(PING_INTERVAL);
    loop {
        let message = tokio::select! {
            next = queue.recv() => match next {
                Some(message) => Message::Binary(encode(&message).into()),
                None => return,
            },
            _ = ping.tick() => Message::Ping(Bytes::new()),
        };
        if !matches!(timeout(WRITE_TIMEOUT, sink.send(message)).await, Ok(Ok(()))) {
            return;
        }
    }
}

async fn read_loop(
    stream: &mut SplitStream<WebSocket>,
    relay: &Relay,
    device: DeviceId,
    replies: &mpsc::WeakSender<ServerMessage>,
) {
    let rate = f64::from(relay.config.bytes_per_second);
    let mut bandwidth = TokenBucket::new(rate * BURST_SECONDS, rate);
    let mut joins = TokenBucket::new(ROOM_JOIN_BURST, ROOM_JOINS_PER_SECOND);

    while let Ok(Some(Ok(message))) = timeout(IDLE_TIMEOUT, stream.next()).await {
        let bytes = match message {
            Message::Binary(bytes) => bytes,
            Message::Ping(_) | Message::Pong(_) => continue,
            Message::Text(_) | Message::Close(_) => return,
        };
        let delay = bandwidth.take(bytes.len() as f64);
        if !delay.is_zero() {
            sleep(delay).await;
        }
        let Ok(message) = decode::<ClientMessage>(&bytes) else {
            tracing::debug!(?device, "closing: malformed message");
            return;
        };
        if !handle(message, relay, device, replies, &mut joins).await {
            return;
        }
    }
}

/// Returns `false` when the client broke the protocol and must be dropped.
async fn handle(
    message: ClientMessage,
    relay: &Relay,
    device: DeviceId,
    replies: &mpsc::WeakSender<ServerMessage>,
    joins: &mut TokenBucket,
) -> bool {
    let hub = &relay.hub;
    let reply = |message| {
        if let Some(sender) = replies.upgrade() {
            let _ = sender.try_send(message);
        }
    };
    match message {
        ClientMessage::Authenticate { .. } => return false,
        ClientMessage::Watch { peers } => {
            if peers.len() > MAX_WATCHED {
                return false;
            }
            hub.watch(device, peers.into_iter().filter(|p| *p != device).collect());
        }
        ClientMessage::Send { to, payload } => {
            if payload.len() > MAX_PAYLOAD {
                return false;
            }
            // Unlinked targets are ignored: presence already told the client.
            if let Some(peer) = hub.route(device, to) {
                let from = device;
                forward(peer, ServerMessage::Deliver { from, payload }).await;
            }
        }
        ClientMessage::OpenRoom { room } => {
            if !is_valid_room(&room) {
                return false;
            }
            reply(match hub.open_room(device, room) {
                Ok(()) => ServerMessage::RoomOpened,
                Err(reason) => ServerMessage::RoomError { reason },
            });
        }
        ClientMessage::JoinRoom { room } => {
            if !is_valid_room(&room) {
                return false;
            }
            let result = if joins.take(1.0).is_zero() {
                hub.join_room(device, &room)
            } else {
                Err(RoomError::RateLimited)
            };
            if let Err(reason) = result {
                reply(ServerMessage::RoomError { reason });
            }
        }
        ClientMessage::LeaveRoom => hub.leave_room(device),
        ClientMessage::RoomSend { payload } => {
            if payload.len() > MAX_PAYLOAD {
                return false;
            }
            if let Some(peer) = hub.room_peer(device) {
                forward(peer, ServerMessage::RoomMessage { payload }).await;
            }
        }
    }
    true
}

/// Waits for room in the receiver's queue, which slows a fast sender down to
/// the receiver's pace instead of buffering without bound.
async fn forward(peer: Outbound, message: ServerMessage) {
    let _ = peer.send_timeout(message, WRITE_TIMEOUT).await;
}
