//! Raw WebSocket clients that do what the real client never would.

use std::net::SocketAddr;
use std::time::Duration;

use ed25519_dalek::SigningKey;
use futures_util::{SinkExt, StreamExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};
use toss_relay::config::Config;
use toss_relay_protocol::{
    ClientMessage, DeviceId, MAX_WATCHED, RoomError, ServerMessage, WS_PATH, decode, encode,
    sign_challenge,
};

const WAIT: Duration = Duration::from_secs(5);
const QUIET: Duration = Duration::from_millis(300);

struct Client {
    socket: WebSocketStream<MaybeTlsStream<TcpStream>>,
    id: DeviceId,
}

async fn relay(config: Config) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(toss_relay::serve(
        listener,
        config,
        std::future::pending::<()>(),
    ));
    address
}

impl Client {
    /// Connects and returns the challenge without answering it.
    async fn open(address: SocketAddr, n: u8) -> (Self, [u8; 32]) {
        let (socket, _) = connect_async(format!("ws://{address}{WS_PATH}"))
            .await
            .unwrap();
        let signing = SigningKey::from_bytes(&[n; 32]).verifying_key().to_bytes();
        let id = DeviceId::from_keys(&signing, &[n; 32]);
        let mut client = Self { socket, id };
        match client.recv().await {
            Some(ServerMessage::Challenge { nonce }) => (client, nonce),
            other => panic!("expected a challenge, got {other:?}"),
        }
    }

    async fn connect(address: SocketAddr, n: u8) -> Self {
        let (mut client, nonce) = Self::open(address, n).await;
        let key = SigningKey::from_bytes(&[n; 32]);
        client.send(&sign_challenge(&key, &[n; 32], &nonce)).await;
        assert_eq!(client.recv().await, Some(ServerMessage::Ready));
        client
    }

    async fn send(&mut self, message: &ClientMessage) {
        self.send_raw(encode(message)).await;
    }

    async fn send_raw(&mut self, bytes: Vec<u8>) {
        let _ = self.socket.send(Message::Binary(bytes.into())).await;
    }

    /// `None` once the relay has closed the connection.
    async fn recv(&mut self) -> Option<ServerMessage> {
        timeout(WAIT, async {
            loop {
                match self.socket.next().await {
                    Some(Ok(Message::Binary(bytes))) => return Some(decode(&bytes).unwrap()),
                    Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
                    _ => return None,
                }
            }
        })
        .await
        .expect("relay should answer or close")
    }

    async fn hears_nothing(&mut self) -> bool {
        timeout(QUIET, async {
            loop {
                match self.socket.next().await {
                    Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
                    other => return other,
                }
            }
        })
        .await
        .is_err()
    }
}

#[tokio::test]
async fn a_signature_for_another_challenge_is_refused() {
    let address = relay(Config::default()).await;
    let (mut client, _) = Client::open(address, 1).await;
    let stale = sign_challenge(&SigningKey::from_bytes(&[1; 32]), &[1; 32], &[0; 32]);
    client.send(&stale).await;
    assert_eq!(client.recv().await, None);
}

#[tokio::test]
async fn nothing_works_before_authentication() {
    let address = relay(Config::default()).await;
    let (mut client, _) = Client::open(address, 1).await;
    client
        .send(&ClientMessage::OpenRoom {
            room: "AAAA".into(),
        })
        .await;
    assert_eq!(client.recv().await, None);
}

#[tokio::test]
async fn garbage_and_excess_end_the_connection() {
    let address = relay(Config::default()).await;
    let peer = DeviceId::from_keys(&[0; 32], &[0; 32]);
    let bad = [
        vec![0xff; 50],
        encode(&ClientMessage::Watch {
            peers: vec![peer; MAX_WATCHED + 1],
        }),
        encode(&ClientMessage::OpenRoom {
            room: "not a room".into(),
        }),
    ];
    for (n, bytes) in bad.into_iter().enumerate() {
        let mut client = Client::connect(address, n as u8 + 1).await;
        client.send_raw(bytes).await;
        assert_eq!(client.recv().await, None, "case {n}");
    }
}

#[tokio::test]
async fn strangers_cannot_reach_or_observe_a_device() {
    let address = relay(Config::default()).await;
    let mut victim = Client::connect(address, 1).await;
    let mut stranger = Client::connect(address, 2).await;
    let peers = vec![victim.id];
    stranger.send(&ClientMessage::Watch { peers }).await;
    stranger
        .send(&ClientMessage::Send {
            to: victim.id,
            payload: vec![1],
        })
        .await;
    assert!(victim.hears_nothing().await);
    assert!(stranger.hears_nothing().await);
}

#[tokio::test]
async fn guessing_rooms_is_rate_limited() {
    let address = relay(Config::default()).await;
    let mut client = Client::connect(address, 1).await;
    let mut limited = false;
    for _ in 0..15 {
        let room = "ZZZZ".to_owned();
        client.send(&ClientMessage::JoinRoom { room }).await;
        limited |= client.recv().await
            == Some(ServerMessage::RoomError {
                reason: RoomError::RateLimited,
            });
    }
    assert!(limited);
}

#[tokio::test]
async fn connections_per_address_are_limited() {
    let address = relay(Config {
        max_connections_per_ip: 2,
        ..Config::default()
    })
    .await;
    let _first = Client::connect(address, 1).await;
    let _second = Client::connect(address, 2).await;
    assert!(
        connect_async(format!("ws://{address}{WS_PATH}"))
            .await
            .is_err()
    );
}
