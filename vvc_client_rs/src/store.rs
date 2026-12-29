use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

fn data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("VvcRemote");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn store_path() -> PathBuf {
    data_dir().join("rust_state.json")
}

pub fn now_iso() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let local = (secs % 86400 + 7 * 3600) % 86400;
    let h = local / 3600;
    let m = (local % 3600) / 60;
    let s = local % 60;
    format!("{h:02}:{m:02}:{s:02}")
}

pub fn generate_pin() -> String {
    format!("{:06}", rand::random::<u32>() % 900_000 + 100_000)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HistoryItem {
    pub id: u64,
    pub remote_id: String,
    #[serde(default)]
    pub alias: String,
    #[serde(default)]
    pub remote_ip: String,
    #[serde(default = "default_direction")]
    pub direction: String,
    #[serde(default = "default_status")]
    pub status: String,
    #[serde(default)]
    pub connected_at: String,
}

fn default_direction() -> String {
    "outgoing".to_string()
}

fn default_status() -> String {
    "connected".to_string()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PersistedData {
    pub peer_id: String,
    pub relay_url: String,
    pub auto_accept: bool,
    pub allow_mouse: bool,
    pub allow_keyboard: bool,
    pub target_fps: u32,
    pub jpeg_quality: u8,
    #[serde(default)]
    pub account_name: String,
    #[serde(default)]
    pub account_role: String,
    #[serde(default)]
    pub admin_token: String,
    #[serde(default)]
    pub next_history_id: u64,
    #[serde(default)]
    pub history: Vec<HistoryItem>,
}

impl Default for PersistedData {
    fn default() -> Self {
        Self {
            peer_id: format!("{:09}", rand::random::<u32>() % 900_000_000 + 100_000_000),
            relay_url: "http://100.83.24.34:8800".to_string(),
            auto_accept: true,
            allow_mouse: true,
            allow_keyboard: true,
            target_fps: 25,
            jpeg_quality: 80,
            account_name: String::new(),
            account_role: String::new(),
            admin_token: String::new(),
            next_history_id: 1,
            history: Vec::new(),
        }
    }
}

pub fn load_data() -> PersistedData {
    let path = store_path();
    if let Ok(raw) = std::fs::read_to_string(&path) {
        if let Ok(mut parsed) = serde_json::from_str::<PersistedData>(&raw) {
            let digits: String = parsed.peer_id.chars().filter(|c| c.is_ascii_digit()).collect();
            if digits.len() != 9 {
                parsed.peer_id = format!("{:09}", rand::random::<u32>() % 900_000_000 + 100_000_000);
            } else {
                parsed.peer_id = digits;
            }
            if parsed.relay_url.trim().is_empty() {
                parsed.relay_url = "http://100.83.24.34:8800".to_string();
            }
            if parsed.next_history_id == 0 {
                parsed.next_history_id = parsed.history.iter().map(|h| h.id).max().unwrap_or(0) + 1;
            }
            return parsed;
        }
    }
    let data = PersistedData::default();
    save_data(&data);
    data
}

pub fn save_data(data: &PersistedData) {
    if let Ok(json) = serde_json::to_string_pretty(data) {
        let _ = std::fs::write(store_path(), json);
    }
}
