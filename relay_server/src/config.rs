//! Configuration from environment variables.

use std::net::SocketAddr;
use std::str::FromStr;

use anyhow::{Context, Result};

const DEFAULT_LISTEN: &str = "0.0.0.0:8080";
const DEFAULT_MAX_CONNECTIONS: usize = 10_000;
const DEFAULT_MAX_CONNECTIONS_PER_IP: usize = 32;
const DEFAULT_BYTES_PER_SECOND: u32 = 8 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct Config {
    pub listen: SocketAddr,
    pub max_connections: usize,
    pub max_connections_per_ip: usize,
    /// Sustained upload rate allowed per connection.
    pub bytes_per_second: u32,
    /// Take the client address from `X-Forwarded-For`. Only enable this behind
    /// a reverse proxy that sets the header itself.
    pub trust_proxy: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            listen: DEFAULT_LISTEN.parse().expect("valid default address"),
            max_connections: DEFAULT_MAX_CONNECTIONS,
            max_connections_per_ip: DEFAULT_MAX_CONNECTIONS_PER_IP,
            bytes_per_second: DEFAULT_BYTES_PER_SECOND,
            trust_proxy: false,
        }
    }
}

impl Config {
    pub fn from_env() -> Result<Self> {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self> {
        fn parse<T: FromStr>(name: &str, value: Option<String>, default: T) -> Result<T>
        where
            T::Err: std::error::Error + Send + Sync + 'static,
        {
            match value {
                Some(text) => text
                    .trim()
                    .parse()
                    .with_context(|| format!("invalid value for {name}")),
                None => Ok(default),
            }
        }
        macro_rules! setting {
            ($name:literal, $default:expr) => {
                parse($name, get($name), $default)?
            };
        }

        let defaults = Self::default();
        Ok(Self {
            listen: setting!("TOSS_LISTEN", defaults.listen),
            max_connections: setting!("TOSS_MAX_CONNECTIONS", defaults.max_connections),
            max_connections_per_ip: setting!(
                "TOSS_MAX_CONNECTIONS_PER_IP",
                defaults.max_connections_per_ip
            ),
            bytes_per_second: setting!("TOSS_BYTES_PER_SECOND", defaults.bytes_per_second).max(1),
            trust_proxy: setting!("TOSS_TRUST_PROXY", defaults.trust_proxy),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_overrides() {
        let config = Config::from_lookup(|_| None).unwrap();
        assert_eq!(config.listen.port(), 8080);
        assert!(!config.trust_proxy);

        let config = Config::from_lookup(|name| match name {
            "TOSS_LISTEN" => Some("127.0.0.1:9000".into()),
            "TOSS_TRUST_PROXY" => Some("true".into()),
            _ => None,
        })
        .unwrap();
        assert_eq!(config.listen.port(), 9000);
        assert!(config.trust_proxy);
    }

    #[test]
    fn invalid_values_name_the_variable() {
        let error =
            Config::from_lookup(|name| (name == "TOSS_LISTEN").then(|| "nope".into())).unwrap_err();
        assert!(error.to_string().contains("TOSS_LISTEN"));
    }
}
