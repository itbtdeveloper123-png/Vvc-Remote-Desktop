use std::path::Path;
use std::sync::atomic::Ordering;

use axum::{
    extract::{Path as AxumPath, Query, State},
    http::{header, StatusCode, Uri},
    response::{IntoResponse, Response},
    routing::{delete, get, post},
    Json, Router,
};
use include_dir::{include_dir, Dir};
use serde::Deserialize;
use serde_json::{json, Value};
use tower_http::cors::CorsLayer;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};

use crate::autostart;
use crate::relay::{format_peer_id, AppRuntime};
use crate::store::{generate_pin, now_iso, save_data, HistoryItem};
use crate::updater;

static STATIC_DIR: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/../app/static");

fn guess_mime(path: &str) -> &'static str {
    if path.ends_with(".html") {
        "text/html; charset=utf-8"
    } else if path.ends_with(".js") || path.ends_with(".mjs") {
        "application/javascript; charset=utf-8"
    } else if path.ends_with(".css") {
        "text/css; charset=utf-8"
    } else if path.ends_with(".svg") {
        "image/svg+xml"
    } else if path.ends_with(".png") {
        "image/png"
    } else if path.ends_with(".ico") {
        "image/x-icon"
    } else if path.ends_with(".json") {
        "application/json"
    } else {
        "application/octet-stream"
    }
}

async fn serve_static(uri: Uri) -> Response {
    let raw = uri.path().trim_start_matches('/');
    let rel = if raw.is_empty() {
        "index.html"
    } else if let Some(stripped) = raw.strip_prefix("static/") {
        stripped
    } else {
        raw
    };

    if let Some(file) = STATIC_DIR.get_file(rel) {
        return (
            StatusCode::OK,
            [(header::CONTENT_TYPE, guess_mime(rel))],
            file.contents(),
        )
            .into_response();
    }

    if let Some(index) = STATIC_DIR.get_file("index.html") {
        return (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
            index.contents(),
        )
            .into_response();
    }

    (StatusCode::NOT_FOUND, "Not found").into_response()
}

fn local_ip() -> String {
    std::net::UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| {
            s.connect("8.8.8.8:80")?;
            Ok(s.local_addr()?.ip().to_string())
        })
        .unwrap_or_else(|_| "127.0.0.1".to_string())
}

async fn api_info(State(rt): State<AppRuntime>) -> impl IntoResponse {
    let (w, h) = unsafe {
        (
            GetSystemMetrics(SM_CXSCREEN).max(1),
            GetSystemMetrics(SM_CYSCREEN).max(1),
        )
    };
    let pin = rt.pin.lock().unwrap().clone();
    let relay_url = rt.relay_url.lock().unwrap().clone();
    let relay_ok = rt.relay_connected.load(Ordering::Relaxed);
    let pending = rt.incoming_requests.lock().unwrap().len();
    let fps = rt.target_fps.load(Ordering::Relaxed);

    Json(json!({
        "peer_id": format_peer_id(&rt.peer_id),
        "hostname": rt.hostname,
        "local_ip": local_ip(),
        "pin": pin,
        "host_token": rt.host_token,
        "is_host": true,
        "width": w,
        "height": h,
        "target_fps": fps,
        "actual_fps": fps,
        "active_sessions": rt.active_streams.load(Ordering::Relaxed),
        "pending_requests": pending,
        "allow_mouse": rt.allow_mouse.load(Ordering::Relaxed),
        "allow_keyboard": rt.allow_keyboard.load(Ordering::Relaxed),
        "cloud_relay_connected": relay_ok,
        "cloud_relay_url": relay_url,
        "ice_servers": [
            {"urls": "stun:stun.l.google.com:19302"},
            {"urls": "stun:stun.cloudflare.com:3478"}
        ]
    }))
}

async fn api_refresh_pin(State(rt): State<AppRuntime>) -> impl IntoResponse {
    let pin = generate_pin();
    *rt.pin.lock().unwrap() = pin.clone();
    Json(json!({ "success": true, "pin": pin }))
}

async fn api_permissions(
    State(rt): State<AppRuntime>,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    let mut guard = rt.data.lock().unwrap();
    if let Some(m) = body.get("allow_mouse").and_then(|v| v.as_bool()) {
        rt.allow_mouse.store(m, Ordering::Relaxed);
        guard.allow_mouse = m;
    }
    if let Some(k) = body.get("allow_keyboard").and_then(|v| v.as_bool()) {
        rt.allow_keyboard.store(k, Ordering::Relaxed);
        guard.allow_keyboard = k;
    }
    save_data(&guard);
    Json(json!({
        "success": true,
        "allow_mouse": rt.allow_mouse.load(Ordering::Relaxed),
        "allow_keyboard": rt.allow_keyboard.load(Ordering::Relaxed)
    }))
}

async fn api_get_autostart() -> impl IntoResponse {
    Json(json!({ "success": true, "enabled": autostart::is_enabled() }))
}

async fn api_set_autostart(Json(body): Json<Value>) -> impl IntoResponse {
    let enabled = body.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false);
    match autostart::set_enabled(enabled) {
        Ok(()) => Json(json!({ "success": true, "enabled": enabled, "message": "Autostart updated" })),
        Err(e) => Json(json!({ "success": false, "enabled": !enabled, "error": e })),
    }
}

async fn api_get_auto_accept(State(rt): State<AppRuntime>) -> impl IntoResponse {
    Json(json!({ "success": true, "enabled": rt.auto_accept.load(Ordering::Relaxed) }))
}

async fn api_set_auto_accept(
    State(rt): State<AppRuntime>,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    let enabled = body.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
    rt.auto_accept.store(enabled, Ordering::Relaxed);
    {
        let mut guard = rt.data.lock().unwrap();
        guard.auto_accept = enabled;
        save_data(&guard);
    }
    Json(json!({ "success": true, "enabled": enabled, "message": "Auto-accept updated" }))
}

async fn api_get_relay(State(rt): State<AppRuntime>) -> impl IntoResponse {
    Json(json!({
        "success": true,
        "relay_url": rt.relay_url.lock().unwrap().clone(),
        "connected": rt.relay_connected.load(Ordering::Relaxed),
        "peer_id": format_peer_id(&rt.peer_id)
    }))
}

async fn api_set_relay(
    State(rt): State<AppRuntime>,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    let mut clean = body
        .get("relay_url")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .trim_end_matches('/')
        .to_string();
    if !clean.is_empty() && !clean.starts_with("http://") && !clean.starts_with("https://") {
        clean = format!("https://{clean}");
    }
    *rt.relay_url.lock().unwrap() = clean.clone();
    {
        let mut guard = rt.data.lock().unwrap();
        guard.relay_url = clean.clone();
        save_data(&guard);
    }
    let _ = rt.reconnect_tx.send(());
    Json(json!({
        "success": true,
        "relay_url": clean,
        "message": "Relay URL updated successfully"
    }))
}

async fn api_display(
    State(rt): State<AppRuntime>,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    if let Some(fps) = body.get("fps").and_then(|v| v.as_u64()) {
        let clamped = (fps as u32).clamp(5, 30);
        rt.target_fps.store(clamped, Ordering::Relaxed);
        let mut guard = rt.data.lock().unwrap();
        guard.target_fps = clamped;
        save_data(&guard);
    }
    Json(json!({ "success": true, "target_fps": rt.target_fps.load(Ordering::Relaxed) }))
}

#[derive(Deserialize)]
struct ResolveQuery {
    target: Option<String>,
}

async fn api_resolve_peer(
    State(rt): State<AppRuntime>,
    Query(q): Query<ResolveQuery>,
) -> impl IntoResponse {
    let target = q.target.unwrap_or_default();
    let clean: String = target.chars().filter(|c| c.is_ascii_digit()).collect();
    if clean.is_empty() {
        return Json(json!({ "success": false, "message": "Target cannot be empty" }));
    }
    if clean == rt.peer_id {
        return Json(json!({ "success": false, "message": "Cannot connect to your own desktop" }));
    }
    let relay_url = rt.relay_url.lock().unwrap().clone();
    Json(json!({
        "success": true,
        "peer_id": clean,
        "type": "relay",
        "relay": true,
        "is_relay": true,
        "online": rt.relay_connected.load(Ordering::Relaxed),
        "relay_url": relay_url
    }))
}

async fn api_peers() -> impl IntoResponse {
    Json(json!({ "success": true, "peers": [] }))
}

async fn api_get_history(State(rt): State<AppRuntime>) -> impl IntoResponse {
    let list = rt.data.lock().unwrap().history.clone();
    Json(json!({ "success": true, "history": list }))
}

async fn api_add_history(
    State(rt): State<AppRuntime>,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    let mut guard = rt.data.lock().unwrap();
    let id = guard.next_history_id;
    guard.next_history_id += 1;
    let item = HistoryItem {
        id,
        remote_id: body
            .get("remote_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        alias: body
            .get("alias")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        remote_ip: body
            .get("remote_ip")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        direction: body
            .get("direction")
            .and_then(|v| v.as_str())
            .unwrap_or("outgoing")
            .to_string(),
        status: body
            .get("status")
            .and_then(|v| v.as_str())
            .unwrap_or("connected")
            .to_string(),
        connected_at: now_iso(),
    };
    guard.history.insert(0, item);
    if guard.history.len() > 30 {
        guard.history.truncate(30);
    }
    save_data(&guard);
    Json(json!({ "success": true, "id": id }))
}

async fn api_delete_history(
    State(rt): State<AppRuntime>,
    AxumPath(id): AxumPath<u64>,
) -> impl IntoResponse {
    let mut guard = rt.data.lock().unwrap();
    guard.history.retain(|h| h.id != id);
    save_data(&guard);
    Json(json!({ "success": true }))
}

async fn api_clear_history(State(rt): State<AppRuntime>) -> impl IntoResponse {
    let mut guard = rt.data.lock().unwrap();
    guard.history.clear();
    save_data(&guard);
    Json(json!({ "success": true }))
}

async fn api_alias(State(rt): State<AppRuntime>, Json(body): Json<Value>) -> impl IntoResponse {
    let remote_id = body.get("remote_id").and_then(|v| v.as_str()).unwrap_or("");
    let alias = body.get("alias").and_then(|v| v.as_str()).unwrap_or("");
    let mut guard = rt.data.lock().unwrap();
    for h in guard.history.iter_mut() {
        if h.remote_id == remote_id {
            h.alias = alias.to_string();
        }
    }
    save_data(&guard);
    Json(json!({ "success": true }))
}

async fn api_incoming_requests(State(rt): State<AppRuntime>) -> impl IntoResponse {
    let reqs = rt.incoming_requests.lock().unwrap().clone();
    Json(json!({ "requests": reqs }))
}

async fn api_respond_incoming(
    State(rt): State<AppRuntime>,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    let req_id = body.get("request_id").and_then(|v| v.as_str()).unwrap_or("");
    let action = body
        .get("action")
        .and_then(|v| v.as_str())
        .unwrap_or("reject")
        .to_lowercase();
    if action == "accept" {
        if let Some(sid) = rt.respond_incoming(req_id, true) {
            return Json(json!({ "success": true, "status": "accepted", "session_id": sid }));
        }
        return Json(json!({ "success": false, "message": "Request expired or not found" }));
    }
    rt.respond_incoming(req_id, false);
    Json(json!({ "success": true, "status": "rejected" }))
}

async fn api_relay_connect_request(
    State(rt): State<AppRuntime>,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    let target = body
        .get("target_peer_id")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let res = rt.request_remote_connect(target).await;
    Json(res)
}

async fn api_files_drives() -> impl IntoResponse {
    let mut drives = Vec::new();
    for letter in b'A'..=b'Z' {
        let p = format!("{}:\\", letter as char);
        if Path::new(&p).exists() {
            drives.push(json!({
                "path": p,
                "label": format!("Local Disk ({}:)", letter as char),
                "name": format!("{}:", letter as char)
            }));
        }
    }
    let home = std::env::var("USERPROFILE").unwrap_or_else(|_| "C:\\".to_string());
    let desktop = format!("{home}\\Desktop");
    let downloads = format!("{home}\\Downloads");
    let documents = format!("{home}\\Documents");
    let mut shortcuts = Vec::new();
    for (name, p) in [
        ("Home", home.clone()),
        ("Desktop", desktop.clone()),
        ("Downloads", downloads),
        ("Documents", documents),
    ] {
        if Path::new(&p).exists() {
            shortcuts.push(json!({ "name": name, "path": p }));
        }
    }
    let default_path = if Path::new(&desktop).exists() {
        desktop
    } else {
        home
    };
    Json(json!({
        "drives": drives,
        "shortcuts": shortcuts,
        "default_path": default_path
    }))
}

#[derive(Deserialize)]
struct ListFilesQuery {
    path: Option<String>,
}

async fn api_files_list(Query(q): Query<ListFilesQuery>) -> impl IntoResponse {
    let dir_path = q.path.unwrap_or_else(|| "C:\\".to_string());
    let Ok(entries) = std::fs::read_dir(&dir_path) else {
        return Json(json!({ "success": false, "items": [], "path": dir_path, "error": "Cannot read directory" }));
    };
    let mut items = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let meta = entry.metadata().ok();
        let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
        let size = if is_dir {
            0
        } else {
            meta.as_ref().map(|m| m.len()).unwrap_or(0)
        };
        items.push(json!({
            "name": name,
            "path": entry.path().display().to_string(),
            "is_dir": is_dir,
            "size": size
        }));
    }
    items.sort_by(|a, b| {
        let ad = a.get("is_dir").and_then(|v| v.as_bool()).unwrap_or(false);
        let bd = b.get("is_dir").and_then(|v| v.as_bool()).unwrap_or(false);
        bd.cmp(&ad).then_with(|| {
            let an = a.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let bn = b.get("name").and_then(|v| v.as_str()).unwrap_or("");
            an.to_lowercase().cmp(&bn.to_lowercase())
        })
    });
    let parent = Path::new(&dir_path)
        .parent()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| dir_path.clone());
    Json(json!({
        "success": true,
        "path": dir_path,
        "parent": parent,
        "items": items
    }))
}

async fn api_update_check() -> impl IntoResponse {
    match updater::check_for_update().await {
        Ok(info) => Json(json!({
            "success": true,
            "current_version": info.current_version,
            "latest_version": info.latest_version,
            "update_available": info.update_available,
            "download_url": info.download_url,
            "asset_name": info.asset_name,
            "asset_size": info.asset_size,
            "release_url": info.release_url,
            "release_notes": info.release_notes,
            "published_at": info.published_at
        })),
        Err(e) => Json(json!({
            "success": false,
            "current_version": updater::CURRENT_VERSION,
            "update_available": false,
            "message": e
        })),
    }
}

async fn api_update_install(body: Option<Json<Value>>) -> impl IntoResponse {
    let url = body.and_then(|Json(v)| {
        v.get("download_url")
            .and_then(|u| u.as_str())
            .map(|s| s.to_string())
    });
    let res = updater::download_and_install(url).await;
    Json(res)
}

async fn api_auth_me(State(rt): State<AppRuntime>) -> impl IntoResponse {
    let g = rt.data.lock().unwrap();
    let logged_in = !g.account_name.trim().is_empty() && !g.account_role.trim().is_empty();
    Json(json!({
        "success": true,
        "logged_in": logged_in,
        "account_name": g.account_name,
        "role": g.account_role,
        "relay_url": g.relay_url,
        "peer_id": format_peer_id(&rt.peer_id),
        "hostname": rt.hostname
    }))
}

async fn api_auth_user(
    State(rt): State<AppRuntime>,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    let name = body
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if name.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "success": false, "message": "Please enter your account name." })),
        );
    }
    {
        let mut g = rt.data.lock().unwrap();
        g.account_name = name.clone();
        g.account_role = "user".to_string();
        g.admin_token.clear();
        save_data(&g);
    }
    let _ = rt.reconnect_tx.send(());
    (
        StatusCode::OK,
        Json(json!({
            "success": true,
            "account_name": name,
            "role": "user"
        })),
    )
}

async fn api_auth_admin(
    State(rt): State<AppRuntime>,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    let username = body
        .get("username")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let password = body
        .get("password")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let relay_url = rt
        .relay_url
        .lock()
        .unwrap()
        .trim_end_matches('/')
        .to_string();
    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "success": false, "message": format!("HTTP error: {e}") })),
            );
        }
    };

    let url = format!("{relay_url}/api/admin/login");
    let resp = client
        .post(&url)
        .json(&json!({ "username": username, "password": password }))
        .send()
        .await;

    match resp {
        Ok(r) if r.status().is_success() => {
            let data: Value = r.json().await.unwrap_or_else(|_| json!({}));
            let token = data
                .get("token")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if token.is_empty() {
                return (
                    StatusCode::UNAUTHORIZED,
                    Json(json!({ "success": false, "message": "Invalid login response from server." })),
                );
            }
            {
                let mut g = rt.data.lock().unwrap();
                g.account_name = username.clone();
                g.account_role = "admin".to_string();
                g.admin_token = token;
                save_data(&g);
            }
            let _ = rt.reconnect_tx.send(());
            (
                StatusCode::OK,
                Json(json!({
                    "success": true,
                    "account_name": username,
                    "role": "admin"
                })),
            )
        }
        Ok(r) if r.status() == reqwest::StatusCode::UNAUTHORIZED => (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "success": false, "message": "Invalid admin username or password." })),
        ),
        Ok(r) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "success": false, "message": format!("Relay server returned HTTP {}", r.status()) })),
        ),
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "success": false, "message": format!("Cannot reach Relay Server ({relay_url}): {e}") })),
        ),
    }
}

async fn api_auth_logout(State(rt): State<AppRuntime>) -> impl IntoResponse {
    let mut g = rt.data.lock().unwrap();
    g.account_name.clear();
    g.account_role.clear();
    g.admin_token.clear();
    save_data(&g);
    Json(json!({ "success": true }))
}

async fn api_admin_devices_proxy(State(rt): State<AppRuntime>) -> impl IntoResponse {
    let (relay_url, token) = {
        let g = rt.data.lock().unwrap();
        (
            g.relay_url.trim_end_matches('/').to_string(),
            g.admin_token.clone(),
        )
    };
    if token.is_empty() {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "success": false, "message": "Admin login required." })),
        );
    }
    let Ok(client) = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
    else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "success": false, "message": "HTTP error" })),
        );
    };
    match client
        .get(format!("{relay_url}/api/admin/devices"))
        .header("Authorization", format!("Bearer {token}"))
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => {
            let v: Value = r.json().await.unwrap_or_else(|_| json!({ "devices": [] }));
            (StatusCode::OK, Json(v))
        }
        Ok(r) if r.status() == reqwest::StatusCode::UNAUTHORIZED => (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "success": false, "message": "Admin session expired. Please sign in again." })),
        ),
        _ => (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "success": false, "message": "Failed to fetch devices from Relay Server." })),
        ),
    }
}

async fn api_admin_alias_proxy(
    State(rt): State<AppRuntime>,
    AxumPath(peer_id): AxumPath<String>,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    let (relay_url, token) = {
        let g = rt.data.lock().unwrap();
        (
            g.relay_url.trim_end_matches('/').to_string(),
            g.admin_token.clone(),
        )
    };
    let Ok(client) = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
    else {
        return Json(json!({ "success": false }));
    };
    let _ = client
        .post(format!("{relay_url}/api/admin/devices/{peer_id}/alias"))
        .header("Authorization", format!("Bearer {token}"))
        .json(&body)
        .send()
        .await;
    Json(json!({ "success": true }))
}

async fn api_admin_delete_proxy(
    State(rt): State<AppRuntime>,
    AxumPath(peer_id): AxumPath<String>,
) -> impl IntoResponse {
    let (relay_url, token) = {
        let g = rt.data.lock().unwrap();
        (
            g.relay_url.trim_end_matches('/').to_string(),
            g.admin_token.clone(),
        )
    };
    let Ok(client) = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
    else {
        return Json(json!({ "success": false }));
    };
    let _ = client
        .delete(format!("{relay_url}/api/admin/devices/{peer_id}"))
        .header("Authorization", format!("Bearer {token}"))
        .send()
        .await;
    Json(json!({ "success": true }))
}

pub fn build_router(rt: AppRuntime) -> Router {
    Router::new()
        .route("/api/info", get(api_info))
        .route("/api/refresh-pin", post(api_refresh_pin))
        .route("/api/permissions", post(api_permissions))
        .route("/api/autostart", get(api_get_autostart).post(api_set_autostart))
        .route(
            "/api/settings/auto-accept",
            get(api_get_auto_accept).post(api_set_auto_accept),
        )
        .route("/api/settings/relay", get(api_get_relay).post(api_set_relay))
        .route("/api/settings/display", post(api_display))
        .route("/api/resolve-peer", get(api_resolve_peer))
        .route("/api/peers", get(api_peers))
        .route(
            "/api/history",
            get(api_get_history)
                .post(api_add_history)
                .delete(api_clear_history),
        )
        .route("/api/history/{id}", delete(api_delete_history))
        .route("/api/history/alias", post(api_alias))
        .route("/api/connect-requests", get(api_incoming_requests))
        .route("/api/connect-request/pending", get(api_incoming_requests))
        .route("/api/connect-request/respond", post(api_respond_incoming))
        .route("/api/relay/connect-request", post(api_relay_connect_request))
        .route("/api/files/drives", get(api_files_drives))
        .route("/api/files/list", get(api_files_list))
        .route("/api/update/check", get(api_update_check))
        .route("/api/update/install", post(api_update_install))
        .route("/api/auth/me", get(api_auth_me))
        .route("/api/auth/user", post(api_auth_user))
        .route("/api/auth/admin", post(api_auth_admin))
        .route("/api/auth/logout", post(api_auth_logout))
        .route("/api/admin/devices", get(api_admin_devices_proxy))
        .route("/api/admin/devices/{peer_id}/alias", post(api_admin_alias_proxy))
        .route("/api/admin/devices/{peer_id}", delete(api_admin_delete_proxy))
        .fallback(serve_static)
        .layer(CorsLayer::permissive())
        .with_state(rt)
}
