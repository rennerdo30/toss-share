//! Toss relay: forwards end-to-end encrypted traffic between paired devices.
//!
//! The relay keeps everything in memory and stores nothing. It learns which
//! device IDs talk to each other and how much, but never any content.

pub mod config;
mod connection;
mod hub;
mod limits;

use std::net::SocketAddr;
use std::sync::Arc;

use axum::Router;
use axum::extract::ws::WebSocketUpgrade;
use axum::extract::{ConnectInfo, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use tokio::net::TcpListener;
use tokio::sync::watch;
use toss_relay_protocol::{HEALTH_PATH, MAX_MESSAGE, WS_PATH};

use crate::config::Config;
use crate::hub::Hub;
use crate::limits::IpLimiter;

pub(crate) struct Relay {
    pub config: Config,
    pub hub: Hub,
    pub ips: IpLimiter,
    /// Closes every connection once its sender is dropped.
    pub closing: watch::Receiver<()>,
}

fn router(config: Config, closing: watch::Receiver<()>) -> Router {
    let relay = Arc::new(Relay {
        ips: IpLimiter::new(config.max_connections_per_ip),
        hub: Hub::new(config.max_connections),
        closing,
        config,
    });
    Router::new()
        .route(HEALTH_PATH, get(|| async { "ok" }))
        .route(WS_PATH, get(upgrade))
        .with_state(relay)
}

/// Serves until `shutdown` resolves.
pub async fn serve(
    listener: TcpListener,
    config: Config,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> std::io::Result<()> {
    // Dropped when this function ends, which ends all WebSockets.
    let (_open, closing) = watch::channel(());
    let app = router(config, closing).into_make_service_with_connect_info::<SocketAddr>();
    tokio::select! {
        result = axum::serve(listener, app) => result,
        // WebSockets never finish on their own, so stop without draining.
        () = shutdown => Ok(()),
    }
}

async fn upgrade(
    State(relay): State<Arc<Relay>>,
    ConnectInfo(remote): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Response {
    let ip = limits::client_ip(&headers, remote.ip(), relay.config.trust_proxy);
    let Some(permit) = relay.ips.acquire(ip) else {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    };
    ws.max_message_size(MAX_MESSAGE)
        .max_frame_size(MAX_MESSAGE)
        .on_upgrade(move |socket| async move {
            connection::run(socket, &relay).await;
            drop(permit);
        })
}
