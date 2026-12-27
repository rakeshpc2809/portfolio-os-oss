use std::env;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

/// Runtime configuration for the optional headless HTTP server.
#[derive(Debug, Clone)]
pub struct ServerConfig {
    pub host: String,
    pub port: u16,
    pub sqlite_path: PathBuf,
    pub api_auth_token: Option<String>,
    pub generated_token_path: Option<PathBuf>,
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
        let env_token = env::var("API_AUTH_TOKEN")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty());

        let (api_auth_token, generated_token_path) = match env_token {
            Some(tok) => (Some(tok), None),
            None => {
                let token_path = sqlite_path
                    .parent()
                    .filter(|p| !p.as_os_str().is_empty())
                    .unwrap_or_else(|| Path::new("."))
                    .join(".api_auth_token");
                match load_or_create_token(&token_path) {
                    Ok(tok) => (Some(tok), Some(token_path)),
                    Err(e) => {
                        eprintln!(
                            "Failed to initialize API auth token at {}: {e}",
                            token_path.display()
                        );
                        (None, None)
                    }
                }
            }
        };

        Self {
            host,
            port,
            sqlite_path,
            api_auth_token,
            generated_token_path,
        }
    }

    pub fn bind_addr(&self) -> String {
        if self.host.contains(':') && !self.host.starts_with('[') {
            format!("[{}]:{}", self.host, self.port)
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }
}

fn load_or_create_token(path: &Path) -> Result<String, String> {
    if let Ok(existing) = fs::read_to_string(path) {
        let trimmed = existing.trim().to_string();
        if !trimmed.is_empty() {
            return Ok(trimmed);
        }
    }
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| format!("CSPRNG failed: {e}"))?;
    let mut hex = String::with_capacity(64);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }

    let mut opts = OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(path).map_err(|e| e.to_string())?;
    file.write_all(format!("{hex}\n").as_bytes())
        .map_err(|e| e.to_string())?;
    Ok(hex)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipv6_bind_addr_is_bracketed() {
        let cfg = ServerConfig {
            host: "::1".to_string(),
            port: 8080,
            sqlite_path: PathBuf::from(":memory:"),
            api_auth_token: Some("t".to_string()),
            generated_token_path: None,
        };
        assert_eq!(cfg.bind_addr(), "[::1]:8080");
    }

    #[test]
    fn ipv4_and_already_bracketed_ipv6_bind_addr() {
        let v4 = ServerConfig {
            host: "127.0.0.1".to_string(),
            port: 9090,
            sqlite_path: PathBuf::from(":memory:"),
            api_auth_token: None,
            generated_token_path: None,
        };
        assert_eq!(v4.bind_addr(), "127.0.0.1:9090");

        let v6 = ServerConfig {
            host: "[::1]".to_string(),
            port: 9090,
            sqlite_path: PathBuf::from(":memory:"),
            api_auth_token: None,
            generated_token_path: None,
        };
        assert_eq!(v6.bind_addr(), "[::1]:9090");
    }
}
