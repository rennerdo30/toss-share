//! Direct connections on the local network: TCP links found through mDNS.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use mdns_sd::{ServiceDaemon, ServiceEvent, ServiceInfo};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Notify, Semaphore, mpsc};
use tokio::time::timeout;
use toss_relay_protocol::{DeviceId, is_valid_room};

use crate::error::{Error, Result};
use crate::link::{Frame, Link};

const SERVICE_TYPE: &str = "_toss._tcp.local.";
const PROTOCOL_VERSION: &str = "2";
const KEY_VERSION: &str = "v";
const KEY_ID: &str = "id";
const KEY_ROOM: &str = "room";
/// Enough of the device ID to recognize a paired device. The handshake then
/// proves the identity, so a collision only costs one failed attempt.
const ID_PREFIX_LEN: usize = 16;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(4);
const OPENING_TIMEOUT: Duration = Duration::from_secs(5);
/// Connections that have not said what they want yet.
const MAX_OPENING: usize = 32;
const ACCEPT_RETRY: Duration = Duration::from_millis(200);

const OPEN_SESSION: u8 = 1;
const OPEN_PAIRING: u8 = 2;

/// First frame on a connection.
pub enum Opening {
    Session,
    Pairing { room: String },
}

impl Opening {
    fn encode(&self) -> Frame {
        match self {
            Self::Session => vec![OPEN_SESSION],
            Self::Pairing { room } => [&[OPEN_PAIRING], room.as_bytes()].concat(),
        }
    }

    fn decode(frame: &[u8]) -> Option<Self> {
        match frame.split_first()? {
            (&OPEN_SESSION, []) => Some(Self::Session),
            (&OPEN_PAIRING, room) => {
                let room = std::str::from_utf8(room).ok()?.to_owned();
                is_valid_room(&room).then_some(Self::Pairing { room })
            }
            _ => None,
        }
    }
}

/// Frames on TCP are a big-endian `u16` length followed by the data.
fn link_over(stream: TcpStream) -> Link {
    let _ = stream.set_nodelay(true);
    let (read, write) = stream.into_split();
    let (ours, theirs) = Link::pair();
    tokio::spawn(read_frames(read, theirs.tx));
    tokio::spawn(write_frames(write, theirs.rx));
    ours
}

async fn read_frames(mut stream: OwnedReadHalf, tx: mpsc::Sender<Frame>) {
    loop {
        let frame = async {
            let len = stream.read_u16().await?;
            let mut frame = vec![0; len.into()];
            stream.read_exact(&mut frame).await?;
            std::io::Result::Ok(frame)
        };
        tokio::select! {
            frame = frame => match frame {
                Ok(frame) => if tx.send(frame).await.is_err() { return },
                Err(_) => return,
            },
            // Nobody is listening any more, so release the socket.
            () = tx.closed() => return,
        }
    }
}

async fn write_frames(mut stream: OwnedWriteHalf, mut rx: mpsc::Receiver<Frame>) {
    while let Some(frame) = rx.recv().await {
        let Ok(len) = u16::try_from(frame.len()) else {
            return;
        };
        let packet = [&len.to_be_bytes(), frame.as_slice()].concat();
        if stream.write_all(&packet).await.is_err() {
            return;
        }
    }
    let _ = stream.shutdown().await;
}

/// Tries addresses in order and announces the purpose of the connection.
pub async fn dial(addresses: &[SocketAddr], opening: &Opening) -> Result<Link> {
    let mut last = Error::NotFound;
    for address in addresses {
        match timeout(CONNECT_TIMEOUT, TcpStream::connect(address)).await {
            Ok(Ok(stream)) => {
                let link = link_over(stream);
                link.send(opening.encode()).await?;
                return Ok(link);
            }
            Ok(Err(error)) => last = error.into(),
            Err(_) => last = Error::Timeout,
        }
    }
    Err(last)
}

/// Accepts connections until the returned future is dropped.
pub async fn listen(listener: TcpListener, on_link: impl Fn(Opening, Link)) {
    let opening = Arc::new(Semaphore::new(MAX_OPENING));
    let (tx, mut rx) = mpsc::channel(MAX_OPENING);
    let accept = async {
        loop {
            let permit = opening.clone().acquire_owned().await;
            let stream = match listener.accept().await {
                Ok((stream, _)) => stream,
                Err(error) => {
                    tracing::warn!(%error, "accept failed");
                    tokio::time::sleep(ACCEPT_RETRY).await;
                    continue;
                }
            };
            let tx = tx.clone();
            tokio::spawn(async move {
                let _permit = permit;
                let mut link = link_over(stream);
                if let Ok(Ok(frame)) = timeout(OPENING_TIMEOUT, link.recv()).await
                    && let Some(opening) = Opening::decode(&frame)
                {
                    let _ = tx.send((opening, link)).await;
                }
            });
        }
    };
    let dispatch = async {
        while let Some((opening, link)) = rx.recv().await {
            on_link(opening, link);
        }
    };
    tokio::join!(accept, dispatch);
}

/// Address of the interface that carries the default route. Connecting a UDP
/// socket sends nothing, it only makes the system choose a source address.
pub fn local_address() -> Option<IpAddr> {
    const DOCUMENTATION_ADDRESS: &str = "192.0.2.1:9";
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect(DOCUMENTATION_ADDRESS).ok()?;
    Some(socket.local_addr().ok()?.ip())
}

#[derive(Clone)]
struct Announcement {
    id_prefix: String,
    room: Option<String>,
    addresses: Vec<SocketAddr>,
}

/// Announces this device and tracks others.
pub struct Discovery {
    daemon: ServiceDaemon,
    id_prefix: String,
    port: u16,
    found: Mutex<HashMap<String, Announcement>>,
    /// Signalled whenever a device appears or changes.
    pub changed: Notify,
}

fn id_prefix(id: DeviceId) -> String {
    let mut text = id.to_string();
    text.truncate(ID_PREFIX_LEN);
    text
}

fn mdns_error(error: mdns_sd::Error) -> Error {
    Error::Network(error.to_string())
}

impl Discovery {
    pub fn start(id: DeviceId, port: u16) -> Result<Arc<Self>> {
        let discovery = Arc::new(Self {
            daemon: ServiceDaemon::new().map_err(mdns_error)?,
            id_prefix: id_prefix(id),
            port,
            found: Mutex::default(),
            changed: Notify::new(),
        });
        discovery.announce(None)?;
        let events = discovery.daemon.browse(SERVICE_TYPE).map_err(mdns_error)?;
        let weak = Arc::downgrade(&discovery);
        tokio::spawn(async move {
            while let Ok(event) = events.recv_async().await {
                let Some(discovery) = weak.upgrade() else {
                    return;
                };
                discovery.handle(event);
            }
        });
        Ok(discovery)
    }

    /// Publishes this device, with the room it is pairing in if any. The
    /// device name is not included, because anyone nearby can read this.
    pub fn announce(&self, room: Option<&str>) -> Result<()> {
        let mut properties = vec![(KEY_VERSION, PROTOCOL_VERSION), (KEY_ID, &self.id_prefix)];
        if let Some(room) = room {
            properties.push((KEY_ROOM, room));
        }
        let host = format!("toss-{}.local.", self.id_prefix);
        let info = ServiceInfo::new(
            SERVICE_TYPE,
            &self.id_prefix,
            &host,
            "",
            self.port,
            properties.as_slice(),
        )
        .map_err(mdns_error)?
        .enable_addr_auto();
        self.daemon.register(info).map_err(mdns_error)
    }

    fn handle(&self, event: ServiceEvent) {
        match event {
            ServiceEvent::ServiceResolved(service) => {
                let get = |key| service.txt_properties.get_property_val_str(key);
                let Some(id) = get(KEY_ID).filter(|id| *id != self.id_prefix) else {
                    return;
                };
                if get(KEY_VERSION) != Some(PROTOCOL_VERSION) {
                    return;
                }
                let announcement = Announcement {
                    id_prefix: id.to_owned(),
                    room: get(KEY_ROOM).map(str::to_owned),
                    addresses: service
                        .get_addresses_v4()
                        .into_iter()
                        .map(|ip| SocketAddr::new(ip.into(), service.port))
                        .collect(),
                };
                self.found
                    .lock()
                    .expect("discovery lock")
                    .insert(service.fullname.clone(), announcement);
                self.changed.notify_waiters();
            }
            ServiceEvent::ServiceRemoved(_, fullname) => {
                self.found.lock().expect("discovery lock").remove(&fullname);
            }
            _ => {}
        }
    }

    fn addresses(&self, matches: impl Fn(&Announcement) -> bool) -> Vec<SocketAddr> {
        self.found
            .lock()
            .expect("discovery lock")
            .values()
            .filter(|a| matches(a))
            .flat_map(|a| a.addresses.clone())
            .collect()
    }

    pub fn find_device(&self, id: DeviceId) -> Vec<SocketAddr> {
        let prefix = id_prefix(id);
        self.addresses(|a| a.id_prefix == prefix)
    }

    pub fn find_room(&self, room: &str) -> Vec<SocketAddr> {
        self.addresses(|a| a.room.as_deref() == Some(room))
    }
}

impl Drop for Discovery {
    fn drop(&mut self) {
        let _ = self.daemon.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::MAX_FRAME;

    #[tokio::test]
    async fn links_carry_frames_and_close() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let (tx, mut rx) = mpsc::unbounded_channel();
        let server = tokio::spawn(listen(listener, move |opening, link| {
            let _ = tx.send((opening, link));
        }));
        let room = "AB23".to_owned();
        let client = dial(&[address], &Opening::Pairing { room }).await.unwrap();
        let (opening, mut accepted) = rx.recv().await.unwrap();
        assert!(matches!(opening, Opening::Pairing { room } if room == "AB23"));

        client.send(vec![1; MAX_FRAME]).await.unwrap();
        client.send(vec![]).await.unwrap();
        drop(client);
        assert_eq!(accepted.recv().await.unwrap().len(), MAX_FRAME);
        assert!(accepted.recv().await.unwrap().is_empty());
        assert!(matches!(accepted.recv().await, Err(Error::Closed)));
        server.abort();
    }

    #[test]
    fn invalid_openings_are_rejected() {
        for bad in [
            &[][..],
            &[0],
            &[9],
            &[OPEN_SESSION, 1],
            &[OPEN_PAIRING, b'a'],
        ] {
            assert!(Opening::decode(bad).is_none());
        }
    }
}
