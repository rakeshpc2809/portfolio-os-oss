mod config;
mod routes;

use portfolio_core::PortfolioCore;
use tokio::net::TcpListener;

use crate::config::ServerConfig;
use crate::routes::AppState;

#[tokio::main]
async fn main() {
    let config = ServerConfig::from_env();

    let normalized_host = config.host.trim_matches(|c| c == '[' || c == ']');
    let is_loopback = matches!(normalized_host, "127.0.0.1" | "localhost" | "::1");
    if config.api_auth_token.is_none() {
        eprintln!(
            "Refusing to start '{}' without an API_AUTH_TOKEN (fail-closed).",
            config.host
        );
        std::process::exit(1);
    }
    if let Some(ref token_path) = config.generated_token_path {
        eprintln!(
            "API_AUTH_TOKEN not set; using auto-generated Bearer token at {} (mode 0600).",
            token_path.display()
        );
    }
    if !is_loopback {
        eprintln!(
            "Refusing to bind to non-loopback host '{}'. portfolio-server is loopback-only (use 127.0.0.1, localhost, or ::1).",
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
