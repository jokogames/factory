//! Persistent local data: player identity, preferences, local world saves
//! (solo / LAN host).

use std::hash::{BuildHasher, Hasher};
use std::path::PathBuf;

use bevy::prelude::*;
use factory_shared::ids::PlayerSecret;

/// Application data directory (computed once).
pub fn data_dir() -> PathBuf {
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(compute_data_dir).clone()
}

fn compute_data_dir() -> PathBuf {
    #[cfg(target_os = "android")]
    {
        if let Some(app) = bevy::android::ANDROID_APP.get()
            && let Some(p) = app.internal_data_path()
        {
            return p;
        }
    }
    if let Ok(p) = std::env::var("FACTORY_DATA_DIR") {
        return PathBuf::from(p);
    }
    #[cfg(target_os = "windows")]
    if let Ok(p) = std::env::var("APPDATA") {
        return PathBuf::from(p).join("neonforge");
    }
    #[cfg(target_os = "macos")]
    if let Ok(h) = std::env::var("HOME") {
        return PathBuf::from(h).join("Library/Application Support/neonforge");
    }
    if let Ok(p) = std::env::var("XDG_DATA_HOME") {
        return PathBuf::from(p).join("neonforge");
    }
    if let Ok(h) = std::env::var("HOME") {
        return PathBuf::from(h).join(".local/share/neonforge");
    }
    PathBuf::from("neonforge-data")
}

#[derive(Resource, Clone, Debug)]
pub struct Profile {
    pub secret: PlayerSecret,
    pub name: String,
    pub last_server: String,
}

fn random_u128() -> u128 {
    let mut out = 0u128;
    for i in 0..2u64 {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u64(i);
        h.write_u128(
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0),
        );
        out = (out << 64) | h.finish() as u128;
    }
    out
}

impl Profile {
    fn path() -> PathBuf {
        data_dir().join("profile.txt")
    }

    pub fn load_or_create() -> Self {
        let mut p = Profile { secret: PlayerSecret(0), name: String::new(), last_server: String::new() };
        if let Ok(text) = std::fs::read_to_string(Self::path()) {
            for line in text.lines() {
                if let Some((k, v)) = line.split_once('=') {
                    match k.trim() {
                        "secret" => p.secret = PlayerSecret(u128::from_str_radix(v.trim(), 16).unwrap_or(0)),
                        "name" => p.name = v.trim().to_string(),
                        "last_server" => p.last_server = v.trim().to_string(),
                        _ => {}
                    }
                }
            }
        }
        let mut changed = false;
        if p.secret.0 == 0 {
            p.secret = PlayerSecret(random_u128());
            changed = true;
        }
        if p.name.is_empty() {
            p.name = p.secret.public_id().default_name();
            changed = true;
        }
        if changed {
            p.save();
        }
        p
    }

    pub fn save(&self) {
        let text = format!(
            "# Profil Factory — ne partage pas la ligne secret\nsecret={:032x}\nname={}\nlast_server={}\n",
            self.secret.0, self.name, self.last_server
        );
        let path = Self::path();
        if let Some(d) = path.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Err(e) = std::fs::write(&path, text) {
            warn!("Cannot write profile {}: {e}", path.display());
        }
    }
}
