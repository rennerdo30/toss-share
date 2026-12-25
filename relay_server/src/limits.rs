//! Abuse limits: connections per address, and rates per connection.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv6Addr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::http::HeaderMap;

const FORWARDED_FOR: &str = "x-forwarded-for";

/// Address used for limiting. The last `X-Forwarded-For` entry is the one the
/// trusted proxy appended; earlier entries are client-controlled.
pub fn client_ip(headers: &HeaderMap, remote: IpAddr, trust_proxy: bool) -> IpAddr {
    let forwarded = || {
        headers
            .get_all(FORWARDED_FOR)
            .iter()
            .next_back()?
            .to_str()
            .ok()?
            .rsplit(',')
            .next()?
            .trim()
            .parse()
            .ok()
    };
    let ip = if trust_proxy {
        forwarded().unwrap_or(remote)
    } else {
        remote
    };
    normalize(ip)
}

/// One IPv6 customer controls at least a whole /64, so limit by that.
fn normalize(ip: IpAddr) -> IpAddr {
    match ip.to_canonical() {
        IpAddr::V6(v6) => {
            let s = v6.segments();
            IpAddr::V6(Ipv6Addr::new(s[0], s[1], s[2], s[3], 0, 0, 0, 0))
        }
        v4 => v4,
    }
}

pub struct IpLimiter {
    max: usize,
    counts: Arc<Mutex<HashMap<IpAddr, usize>>>,
}

/// Frees its slot when dropped.
pub struct IpPermit {
    ip: IpAddr,
    counts: Arc<Mutex<HashMap<IpAddr, usize>>>,
}

impl IpLimiter {
    pub fn new(max: usize) -> Self {
        Self {
            max,
            counts: Arc::default(),
        }
    }

    pub fn acquire(&self, ip: IpAddr) -> Option<IpPermit> {
        let mut counts = self.counts.lock().expect("limiter lock");
        let count = counts.entry(ip).or_insert(0);
        if *count >= self.max {
            return None;
        }
        *count += 1;
        Some(IpPermit {
            ip,
            counts: self.counts.clone(),
        })
    }
}

impl Drop for IpPermit {
    fn drop(&mut self) {
        let mut counts = self.counts.lock().expect("limiter lock");
        if let Some(count) = counts.get_mut(&self.ip) {
            *count -= 1;
            if *count == 0 {
                counts.remove(&self.ip);
            }
        }
    }
}

/// Token bucket. `take` may go into debt and returns how long to wait.
pub struct TokenBucket {
    tokens: f64,
    capacity: f64,
    per_second: f64,
    updated: Instant,
}

impl TokenBucket {
    pub fn new(capacity: f64, per_second: f64) -> Self {
        Self {
            tokens: capacity,
            capacity,
            per_second,
            updated: Instant::now(),
        }
    }

    pub fn take(&mut self, amount: f64) -> Duration {
        let now = Instant::now();
        let refill = now.duration_since(self.updated).as_secs_f64() * self.per_second;
        self.tokens = (self.tokens + refill).min(self.capacity) - amount;
        self.updated = now;
        if self.tokens >= 0.0 {
            Duration::ZERO
        } else {
            Duration::from_secs_f64(-self.tokens / self.per_second)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permits_are_returned_on_drop() {
        let limiter = IpLimiter::new(1);
        let ip = "10.0.0.1".parse().unwrap();
        let permit = limiter.acquire(ip);
        assert!(permit.is_some());
        assert!(limiter.acquire(ip).is_none());
        drop(permit);
        assert!(limiter.acquire(ip).is_some());
    }

    #[test]
    fn forwarded_header_is_used_only_when_trusted() {
        let mut headers = HeaderMap::new();
        headers.insert(FORWARDED_FOR, "6.6.6.6, 1.2.3.4".parse().unwrap());
        let remote = "10.0.0.1".parse().unwrap();
        assert_eq!(client_ip(&headers, remote, false), remote);
        assert_eq!(
            client_ip(&headers, remote, true),
            "1.2.3.4".parse::<IpAddr>().unwrap()
        );
    }

    #[test]
    fn ipv6_is_limited_per_network() {
        let none = HeaderMap::new();
        let a = client_ip(&none, "2001:db8:1:2::1".parse().unwrap(), false);
        let b = client_ip(&none, "2001:db8:1:2:ffff::9".parse().unwrap(), false);
        assert_eq!(a, b);
    }

    #[test]
    fn bucket_allows_a_burst_then_delays() {
        let mut bucket = TokenBucket::new(10.0, 10.0);
        assert_eq!(bucket.take(10.0), Duration::ZERO);
        let wait = bucket.take(10.0);
        assert!(wait > Duration::from_millis(900) && wait <= Duration::from_secs(1));
    }
}
