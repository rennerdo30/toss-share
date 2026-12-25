//! End-to-end tests: real engines, real sockets, real relay.

use std::net::SocketAddr;
use std::path::Path;
use std::time::Duration;

use tempfile::TempDir;
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use tokio::time::{Instant, sleep, timeout};
use toss_core::{
    Config, Content, ContentKind, DeviceId, Engine, Error, Event, FileItem, MasterKey,
    MemoryClipboard, PairingError, PairingFailure, RelayStatus, Route,
};

/// Only reached when something is broken. Generous, because CI can be slow.
const WAIT: Duration = Duration::from_secs(60);
/// Long enough for an unwanted sync to show up.
const SETTLE: Duration = Duration::from_millis(600);

struct Device {
    engine: Engine,
    clipboard: MemoryClipboard,
    master: MasterKey,
    dir: TempDir,
    name: &'static str,
}

async fn start(dir: &Path, name: &str, master: &MasterKey, clipboard: &MemoryClipboard) -> Engine {
    let config = Config {
        data_dir: dir.join("data"),
        download_dir: dir.join("downloads"),
        default_name: name.into(),
        platform: "test".into(),
        listen: "127.0.0.1:0".parse().unwrap(),
        discovery: false,
        clipboard_poll: Duration::from_millis(20),
    };
    Engine::start(config, master, Box::new(clipboard.clone()))
        .await
        .unwrap()
}

impl Device {
    async fn new(name: &'static str) -> Self {
        let _ = tracing_subscriber::fmt()
            .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
            .with_test_writer()
            .try_init();
        let dir = tempfile::tempdir().unwrap();
        let master = MasterKey::generate().unwrap();
        let clipboard = MemoryClipboard::default();
        let engine = start(dir.path(), name, &master, &clipboard).await;
        // Let the worker take its baseline before the first copy.
        sleep(Duration::from_millis(50)).await;
        Self {
            engine,
            clipboard,
            master,
            dir,
            name,
        }
    }

    async fn restart(self) -> Self {
        let Self {
            engine,
            clipboard,
            master,
            dir,
            name,
        } = self;
        drop(engine);
        sleep(Duration::from_millis(100)).await;
        let engine = start(dir.path(), name, &master, &clipboard).await;
        Self {
            engine,
            clipboard,
            master,
            dir,
            name,
        }
    }

    fn set_relay(&self, url: &str) {
        let mut settings = self.engine.snapshot().settings;
        settings.relay_url = Some(url.into());
        self.engine.update_settings(settings).unwrap();
    }

    fn route_to(&self, peer: DeviceId) -> Option<Route> {
        let snapshot = self.engine.snapshot();
        snapshot.peers.iter().find(|p| p.id == peer)?.route
    }

    async fn connected(&self, other: &Self, route: Route) {
        let id = other.engine.device_id();
        eventually("connection", || self.route_to(id) == Some(route)).await;
    }

    async fn has(&self, content: &Content) {
        eventually("clipboard", || {
            self.clipboard.content().as_ref() == Some(content)
        })
        .await;
    }
}

async fn eventually(what: &str, check: impl Fn() -> bool) {
    let deadline = Instant::now() + WAIT;
    while !check() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        sleep(Duration::from_millis(20)).await;
    }
}

fn text(value: &str) -> Content {
    Content::Text(value.into())
}

struct Relay {
    address: SocketAddr,
    stop: Option<oneshot::Sender<()>>,
}

impl Relay {
    async fn start(address: &str) -> Self {
        let listener = TcpListener::bind(address).await.unwrap();
        let address = listener.local_addr().unwrap();
        let (stop, stopped) = oneshot::channel::<()>();
        tokio::spawn(toss_relay::serve(
            listener,
            toss_relay::config::Config::default(),
            async {
                let _ = stopped.await;
            },
        ));
        Self {
            address,
            stop: Some(stop),
        }
    }

    fn url(&self) -> String {
        format!("ws://{}", self.address)
    }
}

async fn paired_locally() -> (Device, Device) {
    let (a, b) = (Device::new("Alpha").await, Device::new("Beta").await);
    let offer = a.engine.start_pairing().unwrap();
    assert_eq!(b.engine.join_pairing(offer.uri).await.unwrap(), "Alpha");
    a.connected(&b, Route::Lan).await;
    b.connected(&a, Route::Lan).await;
    (a, b)
}

/// Pairs with the typed code only, so the local network cannot be used.
async fn paired_over_relay(relay: &Relay) -> (Device, Device) {
    let (a, b) = (Device::new("Alpha").await, Device::new("Beta").await);
    a.set_relay(&relay.url());
    b.set_relay(&relay.url());
    let offer = a.engine.start_pairing().unwrap();
    assert_eq!(b.engine.join_pairing(offer.code).await.unwrap(), "Alpha");
    a.connected(&b, Route::Relay).await;
    b.connected(&a, Route::Relay).await;
    (a, b)
}

#[tokio::test(flavor = "multi_thread")]
async fn local_devices_pair_and_sync_both_ways() {
    let (a, b) = paired_locally().await;
    assert_eq!(a.engine.snapshot().peers[0].name, "Beta");

    a.clipboard.copy(text("from alpha"));
    b.has(&text("from alpha")).await;
    b.clipboard.copy(text("from beta"));
    a.has(&text("from beta")).await;

    // Nothing may bounce back and create endless copies.
    sleep(SETTLE).await;
    assert_eq!(a.engine.history().unwrap().len(), 2);
    assert_eq!(b.engine.history().unwrap().len(), 2);
    let newest = &a.engine.history().unwrap()[0];
    assert_eq!(newest.source.as_deref(), Some("Beta"));
}

#[tokio::test(flavor = "multi_thread")]
async fn every_content_type_arrives_intact() {
    let (a, b) = paired_locally().await;
    let items = [
        Content::Html {
            html: "<b>hi</b>".into(),
            text: "hi".into(),
        },
        Content::Image((0..3_000_000u32).map(|n| (n * 7) as u8).collect()),
        Content::Files(vec![FileItem {
            name: "notes.txt".into(),
            data: vec![1, 2, 3],
        }]),
        text("ünïcödé 🎉"),
    ];
    for item in items {
        a.clipboard.copy(item.clone());
        b.has(&item).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn devices_reconnect_after_a_restart() {
    let relay = Relay::start("127.0.0.1:0").await;
    let (a, b) = paired_over_relay(&relay).await;
    let id = b.engine.device_id();
    let b = b.restart().await;
    assert_eq!(b.engine.device_id(), id, "identity must survive restarts");
    b.connected(&a, Route::Relay).await;
    a.connected(&b, Route::Relay).await;
    a.clipboard.copy(text("still paired"));
    b.has(&text("still paired")).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn relay_syncs_large_items_both_ways() {
    let relay = Relay::start("127.0.0.1:0").await;
    let (a, b) = paired_over_relay(&relay).await;
    let big = Content::Image((0..8_000_000u32).map(|n| (n * 13) as u8).collect());
    a.clipboard.copy(big.clone());
    b.has(&big).await;
    b.clipboard.copy(text("reply"));
    a.has(&text("reply")).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn relay_outage_is_survived() {
    let mut relay = Relay::start("127.0.0.1:0").await;
    let (a, b) = paired_over_relay(&relay).await;
    relay.stop.take();
    let peer = b.engine.device_id();
    eventually("disconnect", || a.route_to(peer).is_none()).await;
    assert_ne!(a.engine.snapshot().relay, RelayStatus::Connected);

    // Copied while offline, delivered once the relay is back.
    a.clipboard.copy(text("written offline"));
    let _relay = Relay::start(&relay.address.to_string()).await;
    b.has(&text("written offline")).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn connections_can_be_replaced_on_demand() {
    let relay = Relay::start("127.0.0.1:0").await;
    let (a, b) = paired_over_relay(&relay).await;
    a.engine.reconnect();
    assert_eq!(a.route_to(b.engine.device_id()), None);
    a.clipboard.copy(text("copied meanwhile"));
    b.has(&text("copied meanwhile")).await;
    b.clipboard.copy(text("and back"));
    a.has(&text("and back")).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn scanning_a_code_also_shares_the_relay() {
    let relay = Relay::start("127.0.0.1:0").await;
    let (a, b) = (Device::new("Alpha").await, Device::new("Beta").await);
    a.set_relay(&relay.url());
    let offer = a.engine.start_pairing().unwrap();
    b.engine.join_pairing(offer.uri).await.unwrap();
    eventually("relay", || {
        b.engine.snapshot().relay == RelayStatus::Connected
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn wrong_codes_are_limited() {
    let relay = Relay::start("127.0.0.1:0").await;
    let (a, b) = (Device::new("Alpha").await, Device::new("Beta").await);
    a.set_relay(&relay.url());
    b.set_relay(&relay.url());
    let mut events = a.engine.events();
    let offer = a.engine.start_pairing().unwrap();
    let (room, secret) = offer.code.split_once('-').unwrap();
    let wrong = if secret == "2222" { "3333" } else { "2222" };
    for _ in 0..3 {
        let result = b.engine.join_pairing(format!("{room}{wrong}")).await;
        assert!(
            matches!(result, Err(Error::Pairing(PairingError::WrongCode))),
            "{result:?}"
        );
    }
    timeout(WAIT, async {
        while events.recv().await.unwrap() != Event::PairingFailed(PairingFailure::TooManyAttempts)
        {
        }
    })
    .await
    .unwrap();
    // The right code is worthless now.
    assert!(b.engine.join_pairing(offer.code.clone()).await.is_err());
    assert!(a.engine.snapshot().peers.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn removing_a_device_unpairs_both_sides() {
    let (a, b) = paired_locally().await;
    a.engine.remove_peer(b.engine.device_id()).unwrap();
    eventually("unpair", || b.engine.snapshot().peers.is_empty()).await;
    a.clipboard.copy(text("private again"));
    sleep(SETTLE).await;
    assert_eq!(b.clipboard.content(), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn confidential_and_disabled_content_stays_local() {
    let (a, b) = paired_locally().await;
    let mut events = a.engine.events();
    a.clipboard.copy_confidential(text("hunter2"));
    timeout(WAIT, async {
        while events.recv().await.unwrap() != Event::ItemConfidential {}
    })
    .await
    .unwrap();

    let mut settings = a.engine.snapshot().settings;
    settings.sync_images = false;
    settings.max_item_mb = 1;
    a.engine.update_settings(settings).unwrap();
    a.clipboard.copy(Content::Image(vec![1, 2, 3]));
    sleep(Duration::from_millis(100)).await;
    a.clipboard.copy(text(&"x".repeat(2 * 1024 * 1024)));
    sleep(SETTLE).await;
    assert_eq!(b.clipboard.content(), None);
    assert!(a.engine.history().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn sync_can_be_paused_per_device_and_overall() {
    let (a, b) = paired_locally().await;
    a.engine.set_peer_sync(b.engine.device_id(), false).unwrap();
    a.clipboard.copy(text("paused"));
    b.clipboard.copy(text("ignored"));
    sleep(SETTLE).await;
    assert_eq!(b.clipboard.content(), Some(text("ignored")));
    assert_eq!(a.clipboard.content(), Some(text("paused")));

    a.engine.set_peer_sync(b.engine.device_id(), true).unwrap();
    let mut settings = a.engine.snapshot().settings;
    settings.auto_send = false;
    a.engine.update_settings(settings).unwrap();
    a.clipboard.copy(text("manual"));
    sleep(SETTLE).await;
    assert_eq!(b.clipboard.content(), Some(text("ignored")));
    a.engine.send_clipboard();
    b.has(&text("manual")).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn received_items_can_wait_for_approval() {
    let (a, b) = paired_locally().await;
    let mut settings = b.engine.snapshot().settings;
    settings.auto_apply = false;
    b.engine.update_settings(settings).unwrap();
    let mut events = b.engine.events();
    a.clipboard.copy(text("on request"));
    let id = timeout(WAIT, async {
        loop {
            if let Event::ItemReceived { id, from, kind } = events.recv().await.unwrap() {
                assert_eq!((from.as_str(), kind), ("Alpha", ContentKind::Text));
                return id;
            }
        }
    })
    .await
    .unwrap();
    assert_eq!(b.clipboard.content(), None);
    b.engine.copy(&id).unwrap();
    b.has(&text("on request")).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn renaming_reaches_connected_devices() {
    let (a, b) = paired_locally().await;
    let mut settings = a.engine.snapshot().settings;
    settings.device_name = "Office Mac".into();
    a.engine.update_settings(settings).unwrap();
    eventually("new name", || {
        b.engine.snapshot().peers[0].name == "Office Mac"
    })
    .await;
}

/// Uses multicast on the real network interface, which CI machines lack.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a network interface with multicast"]
async fn devices_find_each_other_with_mdns() {
    let device = |name: &'static str| async move {
        let dir = tempfile::tempdir().unwrap();
        let clipboard = MemoryClipboard::default();
        let config = Config {
            data_dir: dir.path().join("data"),
            download_dir: dir.path().join("downloads"),
            default_name: name.into(),
            platform: "test".into(),
            listen: "0.0.0.0:0".parse().unwrap(),
            discovery: true,
            clipboard_poll: Duration::from_millis(20),
        };
        let master = MasterKey::generate().unwrap();
        let engine = Engine::start(config, &master, Box::new(clipboard.clone()))
            .await
            .unwrap();
        (engine, clipboard, dir)
    };
    let (a, a_clipboard, _dir_a) = device("Alpha").await;
    let (b, b_clipboard, _dir_b) = device("Beta").await;
    let offer = a.start_pairing().unwrap();
    b.join_pairing(offer.code).await.unwrap();
    eventually("connection", || b.snapshot().peers[0].route.is_some()).await;
    a_clipboard.copy(text("found you"));
    eventually("clipboard", || {
        b_clipboard.content() == Some(text("found you"))
    })
    .await;
}
