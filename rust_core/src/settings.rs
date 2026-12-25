use serde::{Deserialize, Serialize};
use url::{Host, Url};

use crate::content::ContentKind;
use crate::error::{Error, Result};

pub const MAX_NAME_CHARS: usize = 64;
pub const MIN_ITEM_MB: u32 = 1;
/// Items are held in memory while they are sent and received.
pub const MAX_ITEM_MB: u32 = 100;
pub const MAX_HISTORY_ITEMS: u32 = 1000;
const FALLBACK_NAME: &str = "Toss device";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub device_name: String,
    pub relay_url: Option<String>,
    /// Send local copies to paired devices as they happen.
    pub auto_send: bool,
    /// Put received items on the local clipboard.
    pub auto_apply: bool,
    pub sync_text: bool,
    pub sync_images: bool,
    pub sync_files: bool,
    pub max_item_mb: u32,
    pub history_enabled: bool,
    pub history_items: u32,
}

impl Settings {
    pub fn new(device_name: &str) -> Self {
        Self {
            device_name: clean_name(device_name),
            relay_url: None,
            auto_send: true,
            auto_apply: true,
            sync_text: true,
            sync_images: true,
            sync_files: true,
            max_item_mb: 25,
            history_enabled: true,
            history_items: 100,
        }
    }

    /// Normalizes user input, or explains what is wrong with it.
    pub fn validated(mut self) -> Result<Self> {
        self.device_name = clean_name(&self.device_name);
        self.max_item_mb = self.max_item_mb.clamp(MIN_ITEM_MB, MAX_ITEM_MB);
        self.history_items = self.history_items.clamp(1, MAX_HISTORY_ITEMS);
        self.relay_url = match self.relay_url.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(url) => Some(parse_relay_url(url)?.to_string()),
        };
        Ok(self)
    }

    pub fn max_item_bytes(&self) -> usize {
        self.max_item_mb as usize * 1024 * 1024
    }

    pub fn allows(&self, kind: ContentKind) -> bool {
        match kind {
            ContentKind::Text | ContentKind::Html => self.sync_text,
            ContentKind::Image => self.sync_images,
            ContentKind::Files => self.sync_files,
        }
    }
}

/// Names come from other devices and end up in the UI, so they are bounded and
/// stripped of control and direction-changing characters.
pub fn clean_name(name: &str) -> String {
    let name: String = name
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        .take(MAX_NAME_CHARS)
        .collect();
    match name.trim() {
        "" => FALLBACK_NAME.to_owned(),
        trimmed => trimmed.to_owned(),
    }
}

/// Accepts `wss://` (or `https://`) anywhere. Unencrypted `ws://` is limited to
/// local addresses: content stays encrypted either way, but metadata would not.
pub fn parse_relay_url(input: &str) -> Result<Url> {
    const INVALID: Error = Error::Invalid("relay address");
    let with_scheme = if input.contains("://") {
        input.to_owned()
    } else {
        format!("wss://{input}")
    };
    let normalized = with_scheme
        .replacen("https://", "wss://", 1)
        .replacen("http://", "ws://", 1);
    let mut url = Url::parse(&normalized).map_err(|_| INVALID)?;
    let is_local = match url.host() {
        None => return Err(INVALID),
        Some(Host::Domain(name)) => name == "localhost" || name.ends_with(".local"),
        Some(Host::Ipv4(ip)) => ip.is_loopback() || ip.is_private(),
        Some(Host::Ipv6(ip)) => ip.is_loopback() || ip.is_unique_local(),
    };
    match url.scheme() {
        "wss" => {}
        "ws" if is_local => {}
        "ws" => return Err(Error::Invalid("relay address must use wss://")),
        _ => return Err(INVALID),
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(INVALID);
    }
    url.set_query(None);
    url.set_fragment(None);
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relay_urls_must_be_encrypted_unless_local() {
        for good in [
            "wss://relay.example.com",
            "https://relay.example.com/toss",
            "relay.example.com",
            "ws://localhost:8080",
            "http://192.168.1.5:8080",
        ] {
            assert!(parse_relay_url(good).is_ok(), "{good}");
        }
        for bad in [
            "ws://relay.example.com",
            "http://8.8.8.8",
            "ftp://x",
            "",
            "wss://user:pw@relay.example.com",
        ] {
            assert!(parse_relay_url(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn names_are_cleaned() {
        assert_eq!(clean_name("  Mac\u{202e}Book\n "), "MacBook");
        assert_eq!(clean_name("\u{0}"), FALLBACK_NAME);
        assert_eq!(clean_name(&"x".repeat(500)).len(), MAX_NAME_CHARS);
    }

    #[test]
    fn validation_normalizes() {
        let mut settings = Settings::new("a");
        settings.relay_url = Some("  ".into());
        settings.max_item_mb = 9999;
        let settings = settings.validated().unwrap();
        assert_eq!(settings.relay_url, None);
        assert_eq!(settings.max_item_mb, MAX_ITEM_MB);
    }
}
