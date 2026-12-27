use std::env;
use std::path::PathBuf;

/// Runtime configuration for the optional headless HTTP server.
#[derive(Debug, Clone)]
pub struct ServerConfig {
    pub host: String,
    pub port: u16,
    pub sqlite_path: PathBuf,
    pub api_auth_token: Option<String>,
}

impl ServerConfig {
    pub fn from_env() -> Self {
        let host = env::var("CORE_NODE_HOST").unwrap_or_else(|_| "127.0.0.1".to_string());
        let port = env::var("CORE_NODE_PORT")
            .ok()
            .and_then(|v| v.parse::<u16>().ok())
            .unwrap_or(8080);
        let sqlite_path = env::var("SQLITE_PATH")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("./data/tax_ledger.db"));
        let api_auth_token = env::var("API_AUTH_TOKEN")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty());

        Self {
            host,
            port,
            sqlite_path,
            api_auth_token,
        }
    }

    pub fn bind_addr(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }
}
