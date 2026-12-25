//! A device without a UI, for testing the app against something real.
//!
//! Prints a pairing link, then answers every text it receives with an echo.
//!
//! `cargo run --example peer [relay-url]`

use std::time::Duration;

use toss_core::{Config, Content, Engine, Event, MasterKey, NoClipboard};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!("toss-peer-{}", std::process::id()));
    let config = Config {
        data_dir: dir.join("data"),
        download_dir: dir.join("downloads"),
        default_name: "Test Peer".into(),
        platform: "linux".into(),
        listen: "0.0.0.0:0".parse()?,
        discovery: true,
        clipboard_poll: Duration::from_secs(1),
    };
    let engine = Engine::start(config, &MasterKey::generate()?, Box::new(NoClipboard)).await?;
    if let Some(relay) = std::env::args().nth(1) {
        let mut settings = engine.snapshot().settings;
        settings.relay_url = Some(relay);
        engine.update_settings(settings)?;
    }
    let mut events = engine.events();
    let offer = engine.start_pairing()?;
    println!("CODE {}\nURI {}", offer.code, offer.uri);
    loop {
        match events.recv().await? {
            Event::ItemReceived { id, .. } => {
                if let Content::Text(text) = engine.content(&id)? {
                    engine.send(Content::Text(format!("echo: {text}")))?;
                }
                println!("ECHOED");
            }
            Event::PairingFailed(reason) => return Err(format!("{reason:?}").into()),
            event => println!("{event:?}"),
        }
    }
}
