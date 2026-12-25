//! What two connected devices say to each other.

use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;
use tokio::time::{MissedTickBehavior, interval, timeout};

use crate::content::Content;
use crate::error::{Error, Result};
use crate::noise::{Channel, MAX_PLAINTEXT, Receiver, Sender};
use crate::store::ItemId;

const PING_INTERVAL: Duration = Duration::from_secs(10);
/// Silence for this long means the connection is gone.
const DEAD_AFTER: Duration = Duration::from_secs(30);
/// Leaves room for the record header inside one frame.
const CHUNK_LEN: usize = MAX_PLAINTEXT - 16;
/// Encoding overhead allowed on top of the content size limit.
const ENCODING_SLACK: usize = 1024 * 1024;
const CONTROL_BUFFER: usize = 32;
pub const OUTBOX: usize = 8;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Hello {
    pub name: String,
    pub platform: String,
}

#[derive(Serialize, Deserialize)]
enum Record {
    Hello(Hello),
    ItemStart {
        id: ItemId,
        len: u64,
    },
    ItemChunk(Vec<u8>),
    /// The item arrived completely.
    ItemReceived(ItemId),
    Ping,
    Pong,
    /// The other user removed this device.
    Unpair,
}

/// An item to send, already encoded so that all sessions share one buffer.
pub struct OutgoingItem {
    pub id: ItemId,
    pub encoded: Vec<u8>,
}

#[derive(Clone)]
pub enum Outgoing {
    Item(Arc<OutgoingItem>),
    Hello(Hello),
    Unpair,
}

#[derive(Debug)]
pub enum Incoming {
    Hello(Hello),
    Item {
        id: ItemId,
        content: Content,
    },
    Delivered(ItemId),
    /// The item was larger than this device accepts and was discarded.
    TooLarge,
    Unpaired,
}

async fn send(sender: &mut Sender, record: &Record) -> Result<()> {
    let bytes = postcard::to_stdvec(record).map_err(|_| Error::Channel)?;
    sender.send(&bytes).await
}

async fn recv(receiver: &mut Receiver) -> Result<Record> {
    let bytes = timeout(DEAD_AFTER, receiver.recv()).await??;
    postcard::from_bytes(&bytes).map_err(|_| Error::Channel)
}

/// Exchanges greetings. For the responder this also proves that the handshake
/// was live and not a replay, because the greeting uses the fresh session key.
pub async fn greet(channel: &mut Channel, ours: Hello) -> Result<Hello> {
    send(&mut channel.sender, &Record::Hello(ours)).await?;
    match recv(&mut channel.receiver).await? {
        Record::Hello(hello) => Ok(hello),
        _ => Err(Error::Channel),
    }
}

/// Drives a session until either side closes it. `on_incoming` must not block.
pub async fn run(
    channel: Channel,
    outbox: mpsc::Receiver<Outgoing>,
    max_item: impl Fn() -> usize,
    on_incoming: impl Fn(Incoming),
) -> Result<()> {
    let (control, control_rx) = mpsc::channel(CONTROL_BUFFER);
    // Reading and writing progress independently, so two devices sending large
    // items at once cannot block each other.
    tokio::select! {
        result = write_loop(channel.sender, outbox, control_rx) => result,
        result = read_loop(channel.receiver, control, max_item, on_incoming) => result,
    }
}

async fn write_loop(
    mut sender: Sender,
    mut outbox: mpsc::Receiver<Outgoing>,
    mut control: mpsc::Receiver<Record>,
) -> Result<()> {
    let mut ping = interval(PING_INTERVAL);
    ping.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            biased;
            Some(record) = control.recv() => send(&mut sender, &record).await?,
            _ = ping.tick() => send(&mut sender, &Record::Ping).await?,
            next = outbox.recv() => match next {
                None => return Ok(()),
                Some(Outgoing::Unpair) => return send(&mut sender, &Record::Unpair).await,
                Some(Outgoing::Hello(hello)) => send(&mut sender, &Record::Hello(hello)).await?,
                Some(Outgoing::Item(item)) => {
                    send_item(&mut sender, &mut control, &item).await?;
                }
            },
        }
    }
}

async fn send_item(
    sender: &mut Sender,
    control: &mut mpsc::Receiver<Record>,
    item: &OutgoingItem,
) -> Result<()> {
    let start = Record::ItemStart {
        id: item.id,
        len: item.encoded.len() as u64,
    };
    send(sender, &start).await?;
    for chunk in item.encoded.chunks(CHUNK_LEN) {
        send(sender, &Record::ItemChunk(chunk.to_vec())).await?;
        // Keep answering pings during long transfers.
        while let Ok(record) = control.try_recv() {
            send(sender, &record).await?;
        }
    }
    Ok(())
}

struct Partial {
    id: ItemId,
    len: usize,
    /// `None` while an oversized item is being skipped.
    data: Option<Vec<u8>>,
    received: usize,
}

async fn read_loop(
    mut receiver: Receiver,
    control: mpsc::Sender<Record>,
    max_item: impl Fn() -> usize,
    on_incoming: impl Fn(Incoming),
) -> Result<()> {
    let mut partial: Option<Partial> = None;
    loop {
        match recv(&mut receiver).await? {
            Record::Ping => {
                let _ = control.try_send(Record::Pong);
            }
            Record::Pong => {}
            Record::Hello(hello) => on_incoming(Incoming::Hello(hello)),
            Record::ItemReceived(id) => on_incoming(Incoming::Delivered(id)),
            Record::Unpair => {
                on_incoming(Incoming::Unpaired);
                return Ok(());
            }
            Record::ItemStart { id, len } => {
                let len = usize::try_from(len).map_err(|_| Error::Channel)?;
                let accepted = len <= max_item().saturating_add(ENCODING_SLACK);
                if !accepted {
                    on_incoming(Incoming::TooLarge);
                }
                // Memory grows with what actually arrives, not with the claim.
                partial = Some(Partial {
                    id,
                    len,
                    data: accepted.then(Vec::new),
                    received: 0,
                });
            }
            Record::ItemChunk(chunk) => {
                let item = partial.as_mut().ok_or(Error::Channel)?;
                item.received += chunk.len();
                if item.received > item.len || chunk.is_empty() {
                    return Err(Error::Channel);
                }
                if let Some(data) = &mut item.data {
                    data.extend_from_slice(&chunk);
                }
                if item.received == item.len {
                    let Partial { id, data, .. } = partial.take().expect("item in progress");
                    // Skipped items are confirmed too, or they would be resent.
                    let _ = control.try_send(Record::ItemReceived(id));
                    if let Some(data) = data {
                        on_incoming(Incoming::Item {
                            id,
                            content: Content::decode(&data)?,
                        });
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::{Identity, MasterKey};
    use crate::link::Link;
    use crate::noise;
    use std::sync::Mutex;

    async fn channels() -> (Channel, Channel) {
        let alice = Identity::new(&MasterKey::from_bytes([1; 32]));
        let bob = Identity::new(&MasterKey::from_bytes([2; 32]));
        let bob_key =
            x25519_dalek::PublicKey::from(&x25519_dalek::StaticSecret::from(*bob.noise_secret()))
                .to_bytes();
        let (a, b) = Link::pair();
        let (a, b) = tokio::join!(
            noise::connect(&alice, &bob_key, a),
            noise::accept(&bob, b, |_| true)
        );
        (a.unwrap(), b.unwrap().1)
    }

    fn item(n: u8, content: &Content) -> Outgoing {
        Outgoing::Item(Arc::new(OutgoingItem {
            id: [n; 16],
            encoded: content.encode(),
        }))
    }

    /// Runs two sessions until both outboxes are flushed and answered.
    async fn exchange(
        to_b: Vec<Outgoing>,
        to_a: Vec<Outgoing>,
        max_item: usize,
    ) -> (Vec<Incoming>, Vec<Incoming>) {
        let (a, b) = channels().await;
        let (seen_a, seen_b) = (Mutex::new(Vec::new()), Mutex::new(Vec::new()));
        // Every message is seen by its receiver, and items are also confirmed.
        let items = |messages: &[Outgoing]| {
            let is_item = |m: &&Outgoing| matches!(m, Outgoing::Item(_));
            messages.iter().filter(is_item).count()
        };
        let expected_a = to_a.len() + items(&to_b);
        let expected_b = to_b.len() + items(&to_a);
        let (tx_a, rx_a) = mpsc::channel(OUTBOX);
        let (tx_b, rx_b) = mpsc::channel(OUTBOX);
        for message in to_b {
            tx_a.send(message).await.unwrap();
        }
        for message in to_a {
            tx_b.send(message).await.unwrap();
        }
        let sessions = async {
            tokio::join!(
                run(a, rx_a, || max_item, |m| seen_a.lock().unwrap().push(m)),
                run(b, rx_b, || max_item, |m| seen_b.lock().unwrap().push(m)),
            )
        };
        let finished = async {
            while seen_a.lock().unwrap().len() < expected_a
                || seen_b.lock().unwrap().len() < expected_b
            {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        let exchange = async {
            tokio::select! {
                _ = sessions => {}
                () = finished => {}
            }
        };
        timeout(Duration::from_secs(60), exchange)
            .await
            .expect("the exchange stalled");
        (seen_a.into_inner().unwrap(), seen_b.into_inner().unwrap())
    }

    #[tokio::test]
    async fn large_items_cross_in_both_directions() {
        let big = Content::Image((0..5_000_000u32).map(|n| n as u8).collect());
        let limit = 10_000_000;
        let (a, b) = exchange(vec![item(1, &big)], vec![item(2, &big)], limit).await;
        for (seen, theirs, ours) in [(&a, [2; 16], [1; 16]), (&b, [1; 16], [2; 16])] {
            assert!(seen.iter().any(
                |m| matches!(m, Incoming::Item { id, content, .. } if *id == theirs && *content == big)
            ));
            assert!(
                seen.iter()
                    .any(|m| matches!(m, Incoming::Delivered(id) if *id == ours))
            );
        }
    }

    #[tokio::test]
    async fn oversized_items_are_skipped_without_breaking_the_session() {
        let huge = Content::Text("x".repeat(3 * 1024 * 1024));
        let small = Content::Text("small".into());
        let (a, b) = exchange(vec![item(1, &huge), item(2, &small)], vec![], 1024).await;
        assert!(matches!(b[0], Incoming::TooLarge));
        assert!(matches!(&b[1], Incoming::Item { content, .. } if *content == small));
        assert_eq!(a.len(), 2, "both items are confirmed");
    }

    #[tokio::test]
    async fn unpair_ends_the_session() {
        let (_, b) = exchange(vec![Outgoing::Unpair], vec![], 1024).await;
        assert!(matches!(b[..], [Incoming::Unpaired]));
    }

    #[tokio::test]
    async fn greeting_is_mutual() {
        let (mut a, mut b) = channels().await;
        let hello = |name: &str| Hello {
            name: name.into(),
            platform: "test".into(),
        };
        let (a, b) = tokio::join!(greet(&mut a, hello("A")), greet(&mut b, hello("B")));
        assert_eq!(
            (a.unwrap().name, b.unwrap().name),
            ("B".to_owned(), "A".to_owned())
        );
    }
}
