mod api;
mod broker;
mod divutil;
mod divai;
mod funds;
mod cache;
mod fx;
mod news;
mod server;

use std::net::SocketAddr;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,tower_http=warn".into()),
        )
        .init();
    let bind = std::env::var("AINS_BIND").unwrap_or_else(|_| "0.0.0.0:6767".into());
    let port_env = std::env::var("AINS_PORT").ok();
    let bind = port_env.map(|p| format!("0.0.0.0:{}", p)).unwrap_or(bind);
    let secret = std::env::var("AINS_SECRET")
        .or_else(|_| std::env::var("AINS_API_KEY"))
        .ok();
    let addr: SocketAddr = bind.parse().expect("AINS_PORT must be a valid port");
    let app = server::build_app(secret.clone());
    let listener = tokio::net::TcpListener::bind(addr).await.expect("bind");
    tracing::info!(
        "asset-insight-rs listening on http://{}  (docker? {})",
        addr,
        std::path::Path::new("/.dockerenv").exists()
    );
    axum::serve(listener, app).await.unwrap();
}
