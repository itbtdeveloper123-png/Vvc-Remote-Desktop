use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use serde_json::{json, Value};

pub const CHUNK_SIZE: usize = 64 * 1024; // 64 KB raw per chunk

pub fn downloads_dir() -> PathBuf {
    let base = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("Downloads").join("VvcRemote");
    let _ = fs::create_dir_all(&dir);
    dir
}

fn sanitize_filename(name: &str) -> String {
    let base = Path::new(name)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("received_file");
    let cleaned: String = base
        .chars()
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    if cleaned.trim().is_empty() {
        "received_file".to_string()
    } else {
        cleaned
    }
}

fn unique_dest_path(dir: &Path, filename: &str) -> PathBuf {
    let candidate = dir.join(filename);
    if !candidate.exists() {
        return candidate;
    }
    let stem = Path::new(filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("file");
    let ext = Path::new(filename)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    for i in 1..1000 {
        let name = if ext.is_empty() {
            format!("{stem} ({i})")
        } else {
            format!("{stem} ({i}).{ext}")
        };
        let p = dir.join(name);
        if !p.exists() {
            return p;
        }
    }
    dir.join(format!("{stem}_{}", std::process::id()))
}

struct IncomingFile {
    name: String,
    path: PathBuf,
    file: File,
    received: u64,
    total: u64,
}

#[derive(Default)]
pub struct FileReceiver {
    active: HashMap<String, IncomingFile>,
}

impl FileReceiver {
    /// Handles `file_start`, `file_chunk`, `file_end`.
    /// Returns `(status_text, optional_ack_json)`.
    pub fn handle(&mut self, msg: &Value) -> (Option<String>, Option<Value>) {
        let mtype = msg.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let id = msg.get("id").and_then(|v| v.as_str()).unwrap_or("");
        if id.is_empty() {
            return (None, None);
        }

        match mtype {
            "file_start" => {
                let raw_name = msg.get("name").and_then(|v| v.as_str()).unwrap_or("file");
                let size = msg.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
                let safe_name = sanitize_filename(raw_name);
                let dest = unique_dest_path(&downloads_dir(), &safe_name);
                match File::create(&dest) {
                    Ok(file) => {
                        self.active.insert(
                            id.to_string(),
                            IncomingFile {
                                name: safe_name.clone(),
                                path: dest,
                                file,
                                received: 0,
                                total: size,
                            },
                        );
                        (Some(format!("Receiving {safe_name} (0%)...")), None)
                    }
                    Err(e) => (Some(format!("File save error: {e}")), None),
                }
            }
            "file_chunk" => {
                let Some(entry) = self.active.get_mut(id) else {
                    return (None, None);
                };
                if let Some(b64) = msg.get("data").and_then(|v| v.as_str()) {
                    if let Ok(bytes) = B64.decode(b64) {
                        if entry.file.write_all(&bytes).is_ok() {
                            entry.received += bytes.len() as u64;
                            let pct = if entry.total > 0 {
                                ((entry.received as f64 / entry.total as f64) * 100.0).min(100.0)
                                    as u32
                            } else {
                                100
                            };
                            return (
                                Some(format!("Receiving {} ({pct}%)...", entry.name)),
                                None,
                            );
                        }
                    }
                }
                (None, None)
            }
            "file_end" => {
                if let Some(mut entry) = self.active.remove(id) {
                    let _ = entry.file.flush();
                    let saved = entry.path.display().to_string();
                    let ack = json!({
                        "type": "file_ack",
                        "id": id,
                        "name": entry.name,
                        "saved_path": saved
                    });
                    return (
                        Some(format!("Saved: {} → Downloads\\VvcRemote", entry.name)),
                        Some(ack),
                    );
                }
                (None, None)
            }
            _ => (None, None),
        }
    }
}

/// Encodes a local file into chunked JSON messages suitable for streaming over WebSocket.
pub fn encode_file_chunks(path: &Path) -> Result<(String, u64, Vec<Value>), String> {
    let bytes = fs::read(path).map_err(|e| format!("Cannot read file: {e}"))?;
    let total = bytes.len() as u64;
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("file")
        .to_string();
    let id = format!("ft_{}_{}", std::process::id(), rand::random::<u32>());

    let mut msgs = Vec::with_capacity(2 + bytes.len() / CHUNK_SIZE);
    msgs.push(json!({
        "type": "file_start",
        "id": id,
        "name": name,
        "size": total
    }));
    for chunk in bytes.chunks(CHUNK_SIZE) {
        msgs.push(json!({
            "type": "file_chunk",
            "id": id,
            "data": B64.encode(chunk)
        }));
    }
    msgs.push(json!({
        "type": "file_end",
        "id": id
    }));
    Ok((name, total, msgs))
}
