use anyhow::Result;
use base64::{engine::general_purpose, Engine as _};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

/// On-disk config. encrypted_private_key is stored as base64 so the JSON
/// is human-readable (not an array of integers).
#[derive(Serialize, Deserialize, Debug)]
pub struct Config {
    pub public_key: String,
    /// Base64-encoded age-encrypted private key (password-wrapped).
    pub encrypted_private_key_b64: String,
}

impl Config {
    pub fn encrypted_private_key_bytes(&self) -> Result<Vec<u8>> {
        Ok(general_purpose::STANDARD.decode(&self.encrypted_private_key_b64)?)
    }
}

pub fn get_config_dir() -> Result<PathBuf> {
    if let Ok(home) = std::env::var("COOKIE_JAR_HOME") {
        if !home.trim().is_empty() {
            return Ok(PathBuf::from(home));
        }
    }
    let proj_dirs = ProjectDirs::from("com", "rubait", "CookieJar")
        .ok_or_else(|| anyhow::anyhow!("Could not determine project directories"))?;
    Ok(proj_dirs.config_dir().to_path_buf())
}

pub fn get_db_path() -> Result<PathBuf> {
    let config_dir = get_config_dir()?;
    Ok(config_dir.join("jar.db"))
}

fn get_config_path() -> Result<PathBuf> {
    let config_dir = get_config_dir()?;
    Ok(config_dir.join("config.json"))
}

pub fn set_private_permissions(path: &std::path::Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

pub fn save_config(public_key: String, encrypted_private_key: Vec<u8>) -> Result<()> {
    let config = Config {
        public_key,
        encrypted_private_key_b64: general_purpose::STANDARD.encode(&encrypted_private_key),
    };

    let config_path = get_config_path()?;
    if let Some(parent) = config_path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&config_path, serde_json::to_string_pretty(&config)?)?;
    set_private_permissions(&config_path)?;
    Ok(())
}

pub fn load_config() -> Result<Config> {
    let config_path = get_config_path()?;
    if !config_path.exists() {
        anyhow::bail!(
            "Cookie Jar not initialized. Run `cookie-jar init` first."
        );
    }
    let json = fs::read_to_string(config_path)?;
    Ok(serde_json::from_str(&json)?)
}
