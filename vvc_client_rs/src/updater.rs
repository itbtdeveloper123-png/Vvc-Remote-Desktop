use std::path::PathBuf;
use std::process::Command;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const GITHUB_REPO: &str = "itbtdeveloper123-png/Vvc-Remote-Desktop";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Deserialize)]
struct ReleaseAsset {
    name: String,
    browser_download_url: String,
    size: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    published_at: String,
    #[serde(default)]
    assets: Vec<ReleaseAsset>,
}

#[derive(Clone, Debug, Serialize)]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub download_url: Option<String>,
    pub asset_name: Option<String>,
    pub asset_size: Option<u64>,
    pub release_url: String,
    pub release_notes: String,
    pub published_at: String,
}

fn parse_semver(tag: &str) -> (u32, u32, u32) {
    let clean = tag.trim().trim_start_matches(['v', 'V']);
    let mut parts = clean.split('.').map(|p| {
        p.chars()
            .take_while(|c| c.is_ascii_digit())
            .collect::<String>()
            .parse::<u32>()
            .unwrap_or(0)
    });
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

fn is_newer(latest: &str, current: &str) -> bool {
    parse_semver(latest) > parse_semver(current)
}

fn build_http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(format!("VvcRemote-Rust/{CURRENT_VERSION}"))
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))
}

pub async fn check_for_update() -> Result<UpdateInfo, String> {
    let client = build_http_client()?;
    let url = format!("https://api.github.com/repos/{GITHUB_REPO}/releases/latest");
    let resp = client
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("Cannot reach GitHub Releases: {e}"))?;

    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(UpdateInfo {
            current_version: CURRENT_VERSION.to_string(),
            latest_version: CURRENT_VERSION.to_string(),
            update_available: false,
            download_url: None,
            asset_name: None,
            asset_size: None,
            release_url: format!("https://github.com/{GITHUB_REPO}/releases"),
            release_notes: String::new(),
            published_at: String::new(),
        });
    }

    if !resp.status().is_success() {
        return Err(format!("GitHub API returned status {}", resp.status()));
    }

    let release: GitHubRelease = resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse release metadata: {e}"))?;

    let latest_clean = release.tag_name.trim().trim_start_matches(['v', 'V']).to_string();
    let available = is_newer(&latest_clean, CURRENT_VERSION);

    // Prefer VvcRemote_Rust.exe, otherwise any .exe containing VvcRemote (excluding Setup)
    let asset = release
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("VvcRemote_Rust.exe"))
        .or_else(|| {
            release.assets.iter().find(|a| {
                let n = a.name.to_lowercase();
                n.ends_with(".exe") && n.contains("vvcremote") && !n.contains("setup")
            })
        });

    Ok(UpdateInfo {
        current_version: CURRENT_VERSION.to_string(),
        latest_version: latest_clean,
        update_available: available && asset.is_some(),
        download_url: asset.map(|a| a.browser_download_url.clone()),
        asset_name: asset.map(|a| a.name.clone()),
        asset_size: asset.and_then(|a| a.size),
        release_url: if release.html_url.is_empty() {
            format!("https://github.com/{GITHUB_REPO}/releases")
        } else {
            release.html_url
        },
        release_notes: if release.body.is_empty() {
            release.name
        } else {
            release.body
        },
        published_at: release.published_at,
    })
}

pub async fn download_and_install(download_url: Option<String>) -> Value {
    let url = match download_url {
        Some(u) if u.starts_with("https://") => u,
        _ => match check_for_update().await {
            Ok(info) => match info.download_url {
                Some(u) if info.update_available => u,
                _ => {
                    return json!({
                        "success": false,
                        "message": "Already up to date (no newer release asset found)."
                    });
                }
            },
            Err(e) => return json!({ "success": false, "message": e }),
        },
    };

    let client = match reqwest::Client::builder()
        .user_agent(format!("VvcRemote-Rust/{CURRENT_VERSION}"))
        .timeout(std::time::Duration::from_secs(180))
        .build()
    {
        Ok(c) => c,
        Err(e) => return json!({ "success": false, "message": format!("HTTP client error: {e}") }),
    };

    let resp = match client.get(&url).send().await {
        Ok(r) if r.status().is_success() => r,
        Ok(r) => {
            return json!({
                "success": false,
                "message": format!("Download failed (HTTP {})", r.status())
            });
        }
        Err(e) => {
            return json!({
                "success": false,
                "message": format!("Download error: {e}")
            });
        }
    };

    let bytes = match resp.bytes().await {
        Ok(b) if b.len() > 500_000 => b,
        Ok(_) => {
            return json!({
                "success": false,
                "message": "Downloaded file looks incomplete or corrupted."
            });
        }
        Err(e) => {
            return json!({
                "success": false,
                "message": format!("Failed reading download stream: {e}")
            });
        }
    };

    let current_exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(e) => return json!({ "success": false, "message": format!("current_exe error: {e}") }),
    };

    let temp_dir = std::env::temp_dir();
    let new_exe: PathBuf = temp_dir.join("VvcRemote_Rust_update.exe");
    if let Err(e) = std::fs::write(&new_exe, &bytes) {
        return json!({ "success": false, "message": format!("Failed saving update: {e}") });
    }

    let pid = std::process::id();
    let is_bg = std::env::args().any(|a| a == "--background" || a == "--minimized");
    let launch_arg = if is_bg { " -ArgumentList '--background'" } else { "" };
    let ps_path = temp_dir.join("vvc_self_update.ps1");
    let log_path = temp_dir.join("vvc_update.log");

    // Robust PowerShell updater: waits for PID exit, retries Copy-Item across drives, logs result, and relaunches.
    let ps_content = format!(
        "$ErrorActionPreference = 'Continue'\r\n\
         $log = '{log}'\r\n\
         \"[$(Get-Date)] Starting update for PID {pid}\" | Out-File -FilePath $log -Append\r\n\
         for ($i = 0; $i -lt 30; $i++) {{\r\n\
           if (-not (Get-Process -Id {pid} -ErrorAction SilentlyContinue)) {{ break }}\r\n\
           Start-Sleep -Milliseconds 300\r\n\
         }}\r\n\
         Start-Sleep -Milliseconds 700\r\n\
         $copied = $false\r\n\
         for ($i = 0; $i -lt 15; $i++) {{\r\n\
           try {{\r\n\
             Copy-Item -Path '{new_exe}' -Destination '{target_exe}' -Force -ErrorAction Stop\r\n\
             $copied = $true\r\n\
             break\r\n\
           }} catch {{\r\n\
             \"[$(Get-Date)] Copy retry $i failed: $_\" | Out-File -FilePath $log -Append\r\n\
             Start-Sleep -Milliseconds 500\r\n\
           }}\r\n\
         }}\r\n\
         if ($copied) {{\r\n\
           \"[$(Get-Date)] Update copied successfully!\" | Out-File -FilePath $log -Append\r\n\
           Remove-Item -Path '{new_exe}' -Force -ErrorAction SilentlyContinue\r\n\
         }}\r\n\
         Start-Process -FilePath '{target_exe}'{launch_arg}\r\n\
         Remove-Item -Path $MyInvocation.MyCommand.Path -Force -ErrorAction SilentlyContinue\r\n",
        log = log_path.display().to_string().replace('\'', "''"),
        pid = pid,
        new_exe = new_exe.display().to_string().replace('\'', "''"),
        target_exe = current_exe.display().to_string().replace('\'', "''"),
        launch_arg = launch_arg
    );

    if let Err(e) = std::fs::write(&ps_path, ps_content) {
        return json!({ "success": false, "message": format!("Failed creating updater script: {e}") });
    }

    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let spawn_res = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-File",
            &ps_path.display().to_string(),
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();

    if let Err(e) = spawn_res {
        return json!({ "success": false, "message": format!("Failed launching updater: {e}") });
    }

    tokio::spawn(async {
        tokio::time::sleep(std::time::Duration::from_millis(600)).await;
        std::process::exit(0);
    });

    json!({
        "success": true,
        "message": "Update downloaded! Restarting Vvc Remote..."
    })
}
