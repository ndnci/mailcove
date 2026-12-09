//! Shared application state.

use std::collections::HashMap;
use std::net::IpAddr;
use std::ops::Deref;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::sync::Notify;

use crate::auth::oidc::Oidc;
use crate::config::Config;
use crate::db::Db;
use crate::events::EventHub;

#[derive(Clone)]
pub struct AppState(Arc<Inner>);

pub struct Inner {
    pub config: Config,
    pub db: Db,
    pub events: EventHub,
    pub oidc: Option<Oidc>,
    pub http: reqwest::Client,
    pub metrics: Metrics,
    pub login_limiter: RateLimiter,
    /// Wakes the webhook delivery worker.
    pub webhook_wakeup: Notify,
    pub started_at: Instant,
    pub public_url: String,
}

impl Deref for AppState {
    type Target = Inner;
    fn deref(&self) -> &Inner {
        &self.0
    }
}

impl AppState {
    pub fn new(config: Config, db: Db, oidc: Option<Oidc>) -> anyhow::Result<Self> {
        let http = reqwest::Client::builder()
            .user_agent(concat!("Mailcove/", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(config.webhooks.timeout_secs.max(1)))
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        let limit = config.auth.login_rate_limit;
        Ok(Self(Arc::new(Inner {
            public_url: config.public_url(),
            config,
            db,
            events: EventHub::new(),
            oidc,
            http,
            metrics: Metrics::default(),
            login_limiter: RateLimiter::new(limit, Duration::from_secs(60)),
            webhook_wakeup: Notify::new(),
            started_at: Instant::now(),
        })))
    }
}

#[derive(Default)]
pub struct Metrics {
    pub smtp_connections: AtomicU64,
    pub smtp_active: AtomicU64,
    pub imap_connections: AtomicU64,
    pub imap_active: AtomicU64,
    pub messages_received: AtomicU64,
    pub messages_rejected: AtomicU64,
    pub webhook_success: AtomicU64,
    pub webhook_failure: AtomicU64,
}

impl Metrics {
    pub fn inc(counter: &AtomicU64) {
        counter.fetch_add(1, Ordering::Relaxed);
    }
    pub fn dec(counter: &AtomicU64) {
        counter.fetch_sub(1, Ordering::Relaxed);
    }
    pub fn get(counter: &AtomicU64) -> u64 {
        counter.load(Ordering::Relaxed)
    }
}

/// Fixed-window counter per IP, used to slow down password guessing.
pub struct RateLimiter {
    limit: u32,
    window: Duration,
    hits: Mutex<HashMap<IpAddr, (u32, Instant)>>,
}

impl RateLimiter {
    pub fn new(limit: u32, window: Duration) -> Self {
        Self { limit, window, hits: Mutex::new(HashMap::new()) }
    }

    /// Whether the IP is currently blocked.
    pub fn is_blocked(&self, ip: IpAddr) -> bool {
        if self.limit == 0 {
            return false;
        }
        let hits = self.hits.lock().unwrap_or_else(|e| e.into_inner());
        hits.get(&ip).map(|(n, start)| *n >= self.limit && start.elapsed() < self.window).unwrap_or(false)
    }

    /// Records a failure.
    pub fn hit(&self, ip: IpAddr) {
        let mut hits = self.hits.lock().unwrap_or_else(|e| e.into_inner());
        if hits.len() > 10_000 {
            hits.retain(|_, (_, start)| start.elapsed() < self.window);
        }
        let entry = hits.entry(ip).or_insert((0, Instant::now()));
        if entry.1.elapsed() >= self.window {
            *entry = (0, Instant::now());
        }
        entry.0 += 1;
    }

    pub fn reset(&self, ip: IpAddr) {
        self.hits.lock().unwrap_or_else(|e| e.into_inner()).remove(&ip);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limiter_blocks_after_limit() {
        let l = RateLimiter::new(2, Duration::from_secs(60));
        let ip: IpAddr = "10.0.0.1".parse().unwrap();
        assert!(!l.is_blocked(ip));
        l.hit(ip);
        l.hit(ip);
        assert!(l.is_blocked(ip));
        l.reset(ip);
        assert!(!l.is_blocked(ip));
    }
}
