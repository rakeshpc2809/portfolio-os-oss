mod config;
mod routes;

use portfolio_core::PortfolioCore;
use tokio::net::TcpListener;

use crate::config::ServerConfig;
use crate::routes::AppState;

#[tokio::main]
async fn main() {
    let config = ServerConfig::from_env();

    let is_loopback = matches!(config.host.as_str(), "127.0.0.1" | "localhost" | "::1");
    if !is_loopback && config.api_auth_token.is_none() {
        eprintln!(
            "Refusing to bind to non-loopback host '{}' without API_AUTH_TOKEN set.",
            config.host
        );
        std::process::exit(1);
    }

    let core = PortfolioCore::open(&config.sqlite_path).expect("failed to open SQLite database");
    let bind_addr = config.bind_addr();

    let app = routes::router(AppState { config, core });

    let listener = TcpListener::bind(&bind_addr)
        .await
        .expect("failed to bind TCP listener");

    println!("Portfolio OS (optional HTTP server) listening on http://{bind_addr}");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .expect("server error");
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    println!("Shutting down cleanly.");
}
