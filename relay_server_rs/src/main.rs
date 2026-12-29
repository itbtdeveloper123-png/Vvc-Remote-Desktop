use std::{
    collections::{HashMap, HashSet},
    net::SocketAddr,
    path::PathBuf,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        ConnectInfo, Path, Query, State,
    },
    http::{header, HeaderMap, StatusCode},
    response::{Html, IntoResponse},
    routing::{delete, get, post},
    Json, Router,
};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::{mpsc, Mutex, Notify, RwLock};
use tower_http::cors::CorsLayer;
use tracing::{error, info, warn};

const ADMIN_HTML: &str = include_str!("admin.html");

fn now_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
}

fn normalize_id(raw: &str) -> String {
    raw.chars().filter(|c| c.is_ascii_digit()).collect()
}

fn devices_file() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("devices.json")))
        .unwrap_or_else(|| PathBuf::from("devices.json"))
}

fn load_devices() -> HashMap<String, DeviceRecord> {
    let path = devices_file();
    if let Ok(raw) = std::fs::read_to_string(&path) {
        if let Ok(map) = serde_json::from_str::<HashMap<String, DeviceRecord>>(&raw) {
            return map;
        }
    }
    HashMap::new()
}

fn save_devices(map: &HashMap<String, DeviceRecord>) {
    if let Ok(text) = serde_json::to_string_pretty(map) {
        let _ = std::fs::write(devices_file(), text);
    }
}

fn generate_token() -> String {
    let t = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!("adm_{t:x}_{:x}", std::process::id())
}

#[derive(Clone, Serialize, Deserialize)]
struct DeviceRecord {
    peer_id: String,
    #[serde(default)]
    hostname: String,
    #[serde(default)]
    alias: String,
    #[serde(default)]
    ip: String,
    #[serde(default)]
    last_seen: f64,
}

#[derive(Clone, Serialize)]
struct PeerMeta {
    raw_id: String,
    hostname: String,
    connected_at: f64,
    last_ping: f64,
    ip: String,
}

type SignalTx = mpsc::UnboundedSender<Message>;

struct PeerEntry {
    tx: SignalTx,
    meta: PeerMeta,
    conn_id: u64,
}

/// Zero-bufferbloat single-slot latest-frame buffer for host -> client video frames.
#[derive(Default)]
struct LatestFrameSlot {
    frame: Mutex<Option<Vec<u8>>>,
    notify: Notify,
}

impl LatestFrameSlot {
    async fn push(&self, bytes: Vec<u8>) {
        let mut guard = self.frame.lock().await;
        *guard = Some(bytes);
        drop(guard);
        self.notify.notify_one();
    }

    async fn take(&self) -> Option<Vec<u8>> {
        self.frame.lock().await.take()
    }
}

struct StreamEndpoint {
    tx: SignalTx,
    conn_id: u64,
    latest_frame: Arc<LatestFrameSlot>,
}

struct StreamSession {
    host: Option<StreamEndpoint>,
    client: Option<StreamEndpoint>,
}

struct AppState {
    next_conn_id: std::sync::atomic::AtomicU64,
    peers: RwLock<HashMap<String, PeerEntry>>,
    devices: RwLock<HashMap<String, DeviceRecord>>,
    streams: RwLock<HashMap<String, StreamSession>>,
    admin_user: String,
    admin_pass: String,
    admin_tokens: RwLock<HashSet<String>>,
}

impl AppState {
    fn new() -> Self {
        let admin_user = std::env::var("ADMIN_USER").unwrap_or_else(|_| "superadmin".to_string());
        let admin_pass = std::env::var("ADMIN_PASS").unwrap_or_else(|_| "admin!@#".to_string());
        Self {
            next_conn_id: std::sync::atomic::AtomicU64::new(1),
            peers: RwLock::new(HashMap::new()),
            devices: RwLock::new(load_devices()),
            streams: RwLock::new(HashMap::new()),
            admin_user,
            admin_pass,
            admin_tokens: RwLock::new(HashSet::new()),
        }
    }

    fn alloc_conn_id(&self) -> u64 {
        self.next_conn_id
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    }

    async fn is_admin_authorized(&self, headers: &HeaderMap) -> bool {
        let Some(auth) = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()) else {
            return false;
        };
        let token = auth.strip_prefix("Bearer ").unwrap_or(auth).trim();
        if token.is_empty() {
            return false;
        }
        self.admin_tokens.read().await.contains(token)
    }

    async fn register_peer(
        &self,
        raw_id: String,
        hostname: String,
        is_admin_viewer: bool,
        tx: SignalTx,
        client_ip: String,
    ) -> Result<(String, u64), &'static str> {
        let norm_id = normalize_id(&raw_id);
        if norm_id.is_empty() {
            return Err("Invalid peer ID");
        }
        let conn_id = self.alloc_conn_id();
        let now = now_secs();
        let entry = PeerEntry {
            tx,
            meta: PeerMeta {
                raw_id,
                hostname: hostname.clone(),
                connected_at: now,
                last_ping: now,
                ip: client_ip.clone(),
            },
            conn_id,
        };

        let mut peers = self.peers.write().await;
        if let Some(old) = peers.insert(norm_id.clone(), entry) {
            let _ = old.tx.send(Message::Close(None));
        }
        let total = peers.len();
        drop(peers);

        // Save staff computers in persistent registry (skip temporary admin browser viewers)
        if !is_admin_viewer {
            let mut devs = self.devices.write().await;
            let rec = devs.entry(norm_id.clone()).or_insert(DeviceRecord {
                peer_id: norm_id.clone(),
                hostname: String::new(),
                alias: String::new(),
                ip: String::new(),
                last_seen: now,
            });
            if !hostname.trim().is_empty() {
                rec.hostname = hostname;
            }
            rec.ip = client_ip.clone();
            rec.last_seen = now;
            save_devices(&devs);
        }

        info!("[+] Registered Peer {norm_id} from {client_ip} (Total Online: {total})");
        Ok((norm_id, conn_id))
    }

    async fn unregister_peer(&self, norm_id: &str, conn_id: u64, is_admin_viewer: bool) {
        let mut peers = self.peers.write().await;
        let should_remove = peers
            .get(norm_id)
            .map(|e| e.conn_id == conn_id)
            .unwrap_or(false);
        if should_remove {
            peers.remove(norm_id);
            let total = peers.len();
            drop(peers);
            if !is_admin_viewer {
                let mut devs = self.devices.write().await;
                if let Some(rec) = devs.get_mut(norm_id) {
                    rec.last_seen = now_secs();
                    save_devices(&devs);
                }
            }
            info!("[-] Unregistered Peer {norm_id} (Total Online: {total})");
        }
    }

    async fn touch_ping(&self, norm_id: &str) {
        let now = now_secs();
        if let Some(entry) = self.peers.write().await.get_mut(norm_id) {
            entry.meta.last_ping = now;
        }
    }

    async fn forward_signal(&self, target_raw: &str, payload: &Value) -> bool {
        let target_norm = normalize_id(target_raw);
        let tx = self.peers.read().await.get(&target_norm).map(|e| e.tx.clone());
        match tx {
            Some(tx) => match serde_json::to_string(payload) {
                Ok(text) => tx.send(Message::Text(text.into())).is_ok(),
                Err(_) => false,
            },
            None => {
                warn!("[!] Forward failed: Target {target_norm} is offline.");
                false
            }
        }
    }
}

#[derive(Deserialize)]
struct SignalQuery {
    hostname: Option<String>,
    role: Option<String>,
}

#[derive(Deserialize)]
struct StreamQuery {
    role: Option<String>,
}

#[derive(Deserialize)]
struct LoginReq {
    username: String,
    password: String,
}

#[derive(Deserialize)]
struct AliasReq {
    alias: String,
}

async fn root(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let count = state.peers.read().await.len();
    Json(json!({
        "service": "Vvc Remote Central Signaling Server",
        "status": "online",
        "version": "2.1.0-rust-admin",
        "online_peers_count": count
    }))
}

async fn admin_page() -> impl IntoResponse {
    Html(ADMIN_HTML)
}

async fn admin_login(
    State(state): State<Arc<AppState>>,
    Json(req): Json<LoginReq>,
) -> impl IntoResponse {
    if req.username == state.admin_user && req.password == state.admin_pass {
        let token = generate_token();
        state.admin_tokens.write().await.insert(token.clone());
        return (
            StatusCode::OK,
            Json(json!({
                "success": true,
                "token": token,
                "username": req.username
            })),
        );
    }
    (
        StatusCode::UNAUTHORIZED,
        Json(json!({
            "success": false,
            "message": "Invalid admin username or password"
        })),
    )
}

async fn admin_devices(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if !state.is_admin_authorized(&headers).await {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "success": false, "message": "Unauthorized" })),
        );
    }

    let peers = state.peers.read().await;
    let devs = state.devices.read().await;
    let mut list: Vec<Value> = Vec::new();
    let mut seen = HashSet::new();

    for (pid, rec) in devs.iter() {
        seen.insert(pid.clone());
        let online_meta = peers.get(pid).map(|e| &e.meta);
        list.push(json!({
            "peer_id": pid,
            "hostname": online_meta.map(|m| m.hostname.clone()).filter(|h| !h.is_empty()).unwrap_or_else(|| rec.hostname.clone()),
            "alias": rec.alias,
            "ip": online_meta.map(|m| m.ip.clone()).unwrap_or_else(|| rec.ip.clone()),
            "online": online_meta.is_some(),
            "last_seen": online_meta.map(|m| m.last_ping).unwrap_or(rec.last_seen),
        }));
    }

    // Include any online peer not yet persisted (e.g., Python client without registry)
    for (pid, entry) in peers.iter() {
        if !seen.contains(pid) && !pid.starts_with("999000") {
            list.push(json!({
                "peer_id": pid,
                "hostname": entry.meta.hostname,
                "alias": "",
                "ip": entry.meta.ip,
                "online": true,
                "last_seen": entry.meta.last_ping,
            }));
        }
    }

    list.sort_by(|a, b| {
        let ao = a.get("online").and_then(|v| v.as_bool()).unwrap_or(false);
        let bo = b.get("online").and_then(|v| v.as_bool()).unwrap_or(false);
        bo.cmp(&ao).then_with(|| {
            let at = a.get("last_seen").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let bt = b.get("last_seen").and_then(|v| v.as_f64()).unwrap_or(0.0);
            bt.partial_cmp(&at).unwrap_or(std::cmp::Ordering::Equal)
        })
    });

    let online_count = list
        .iter()
        .filter(|d| d.get("online").and_then(|v| v.as_bool()).unwrap_or(false))
        .count();

    (
        StatusCode::OK,
        Json(json!({
            "success": true,
            "total": list.len(),
            "online": online_count,
            "devices": list
        })),
    )
}

async fn admin_set_alias(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(peer_id): Path<String>,
    Json(req): Json<AliasReq>,
) -> impl IntoResponse {
    if !state.is_admin_authorized(&headers).await {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "success": false, "message": "Unauthorized" })),
        );
    }
    let norm = normalize_id(&peer_id);
    let mut devs = state.devices.write().await;
    let rec = devs.entry(norm.clone()).or_insert(DeviceRecord {
        peer_id: norm,
        hostname: String::new(),
        alias: String::new(),
        ip: String::new(),
        last_seen: now_secs(),
    });
    rec.alias = req.alias.trim().to_string();
    save_devices(&devs);
    (StatusCode::OK, Json(json!({ "success": true })))
}

async fn admin_delete_device(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(peer_id): Path<String>,
) -> impl IntoResponse {
    if !state.is_admin_authorized(&headers).await {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "success": false, "message": "Unauthorized" })),
        );
    }
    let norm = normalize_id(&peer_id);
    let mut devs = state.devices.write().await;
    devs.remove(&norm);
    save_devices(&devs);
    (StatusCode::OK, Json(json!({ "success": true })))
}

async fn list_peers(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let peers_guard = state.peers.read().await;
    let peers: Vec<String> = peers_guard.keys().cloned().collect();
    Json(json!({
        "count": peers.len(),
        "peers": peers
    }))
}

async fn resolve_peer(
    State(state): State<Arc<AppState>>,
    Path(peer_id): Path<String>,
) -> impl IntoResponse {
    let norm_id = normalize_id(&peer_id);
    let peers = state.peers.read().await;
    let meta = peers.get(&norm_id).map(|e| e.meta.clone());
    let online = meta.is_some();
    Json(json!({
        "peer_id": norm_id,
        "online": online,
        "meta": meta
    }))
}

async fn ws_signal_handler(
    ws: WebSocketUpgrade,
    State(state): State<Arc<AppState>>,
    Path(peer_id): Path<String>,
    Query(query): Query<SignalQuery>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
) -> impl IntoResponse {
    let client_ip = addr.ip().to_string();
    let hostname = query.hostname.unwrap_or_default();
    let is_admin_viewer = query.role.as_deref() == Some("admin");
    ws.on_upgrade(move |socket| {
        handle_signal_socket(socket, state, peer_id, hostname, is_admin_viewer, client_ip)
    })
}

async fn handle_signal_socket(
    socket: WebSocket,
    state: Arc<AppState>,
    raw_id: String,
    hostname: String,
    is_admin_viewer: bool,
    client_ip: String,
) {
    let (mut ws_tx, mut ws_rx) = socket.split();
    let (tx, mut rx) = mpsc::unbounded_channel::<Message>();

    let writer = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            if ws_tx.send(msg).await.is_err() {
                break;
            }
        }
    });

    let (norm_id, conn_id) = match state
        .register_peer(raw_id, hostname, is_admin_viewer, tx.clone(), client_ip)
        .await
    {
        Ok(res) => res,
        Err(err) => {
            error!("Rejected signaling registration: {err}");
            let _ = tx.send(Message::Close(None));
            writer.abort();
            return;
        }
    };

    let welcome = json!({
        "type": "registered",
        "peer_id": norm_id,
        "message": "Successfully connected to Vvc Global Signaling Server"
    });
    let _ = tx.send(Message::Text(welcome.to_string().into()));

    while let Some(Ok(msg)) = ws_rx.next().await {
        let text = match msg {
            Message::Text(t) => t,
            Message::Close(_) => break,
            Message::Ping(p) => {
                let _ = tx.send(Message::Pong(p));
                continue;
            }
            _ => continue,
        };

        let mut data: Value = match serde_json::from_str(&text) {
            Ok(v) => v,
            Err(_) => continue,
        };

        let msg_type = data.get("type").and_then(|v| v.as_str()).unwrap_or("");
        if msg_type == "ping" {
            state.touch_ping(&norm_id).await;
            let pong = json!({ "type": "pong", "time": now_secs() });
            let _ = tx.send(Message::Text(pong.to_string().into()));
            continue;
        }

        let target = match data.get("to").and_then(|v| v.as_str()) {
            Some(t) if !t.is_empty() => t.to_string(),
            _ => continue,
        };

        if let Some(obj) = data.as_object_mut() {
            obj.insert("from".to_string(), Value::String(norm_id.clone()));
        }

        if !state.forward_signal(&target, &data).await {
            let offline_msg = json!({
                "type": "peer_offline",
                "target": target,
                "message": format!("Partner address '{target}' is currently offline or unreachable.")
            });
            let _ = tx.send(Message::Text(offline_msg.to_string().into()));
        }
    }

    state
        .unregister_peer(&norm_id, conn_id, is_admin_viewer)
        .await;
    drop(tx);
    let _ = writer.await;
}

async fn ws_stream_handler(
    ws: WebSocketUpgrade,
    State(state): State<Arc<AppState>>,
    Path(session_id): Path<String>,
    Query(query): Query<StreamQuery>,
) -> impl IntoResponse {
    let role = query.role.unwrap_or_else(|| "client".to_string());
    let is_host = role == "host";
    ws.on_upgrade(move |socket| handle_stream_socket(socket, state, session_id, is_host))
}

async fn handle_stream_socket(
    socket: WebSocket,
    state: Arc<AppState>,
    session_id: String,
    is_host: bool,
) {
    let role_label = if is_host { "HOST" } else { "CLIENT" };
    let conn_id = state.alloc_conn_id();
    let (mut ws_tx, mut ws_rx) = socket.split();
    let (tx, mut rx) = mpsc::unbounded_channel::<Message>();
    let latest_frame = Arc::new(LatestFrameSlot::default());

    let writer = if is_host {
        tokio::spawn(async move {
            while let Some(msg) = rx.recv().await {
                if ws_tx.send(msg).await.is_err() {
                    break;
                }
            }
        })
    } else {
        let slot = latest_frame.clone();
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    biased;
                    maybe_msg = rx.recv() => {
                        match maybe_msg {
                            Some(msg) => {
                                if ws_tx.send(msg).await.is_err() {
                                    break;
                                }
                            }
                            None => break,
                        }
                    }
                    _ = slot.notify.notified() => {
                        while let Some(frame) = slot.take().await {
                            if ws_tx.send(Message::Binary(frame.into())).await.is_err() {
                                return;
                            }
                        }
                    }
                }
            }
        })
    };

    let peer_tx_on_join = {
        let mut streams = state.streams.write().await;
        let sess = streams.entry(session_id.clone()).or_insert(StreamSession {
            host: None,
            client: None,
        });
        let ep = StreamEndpoint {
            tx: tx.clone(),
            conn_id,
            latest_frame: latest_frame.clone(),
        };
        if is_host {
            if let Some(old) = sess.host.replace(ep) {
                let _ = old.tx.send(Message::Close(None));
            }
            sess.client.as_ref().map(|p| p.tx.clone())
        } else {
            if let Some(old) = sess.client.replace(ep) {
                let _ = old.tx.send(Message::Close(None));
            }
            sess.host.as_ref().map(|p| p.tx.clone())
        }
    };

    info!("[StreamBridge] {role_label} joined stream session: {session_id}");

    if let Some(peer_tx) = peer_tx_on_join {
        let role_str = if is_host { "host" } else { "client" };
        let other_role_str = if is_host { "client" } else { "host" };
        let _ = peer_tx.send(Message::Text(
            json!({ "type": "peer_connected", "role": role_str })
                .to_string()
                .into(),
        ));
        let _ = tx.send(Message::Text(
            json!({ "type": "peer_connected", "role": other_role_str })
                .to_string()
                .into(),
        ));
    }

    while let Some(Ok(msg)) = ws_rx.next().await {
        match msg {
            Message::Binary(bytes) if !bytes.is_empty() => {
                let streams = state.streams.read().await;
                if let Some(sess) = streams.get(&session_id) {
                    if is_host {
                        if let Some(client) = &sess.client {
                            let slot = client.latest_frame.clone();
                            drop(streams);
                            slot.push(bytes.to_vec()).await;
                        }
                    } else if let Some(host) = &sess.host {
                        let _ = host.tx.send(Message::Binary(bytes));
                    }
                }
            }
            Message::Text(text) if !text.is_empty() => {
                let streams = state.streams.read().await;
                if let Some(sess) = streams.get(&session_id) {
                    let target = if is_host {
                        sess.client.as_ref()
                    } else {
                        sess.host.as_ref()
                    };
                    if let Some(peer) = target {
                        let _ = peer.tx.send(Message::Text(text));
                    }
                }
            }
            Message::Ping(p) => {
                let _ = tx.send(Message::Pong(p));
            }
            Message::Close(_) => break,
            _ => {}
        }
    }

    {
        let mut streams = state.streams.write().await;
        if let Some(sess) = streams.get_mut(&session_id) {
            if is_host {
                if sess.host.as_ref().map(|e| e.conn_id) == Some(conn_id) {
                    sess.host = None;
                }
            } else if sess.client.as_ref().map(|e| e.conn_id) == Some(conn_id) {
                sess.client = None;
            }
            if sess.host.is_none() && sess.client.is_none() {
                streams.remove(&session_id);
            }
        }
    }

    info!("[StreamBridge] {role_label} left stream session: {session_id}");
    drop(tx);
    latest_frame.notify.notify_one();
    let _ = writer.await;
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "vvc_relay_server=info".into()),
        )
        .init();

    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(8800);
    let host = std::env::var("HOST").unwrap_or_else(|_| "0.0.0.0".to_string());
    let addr: SocketAddr = format!("{host}:{port}")
        .parse()
        .expect("Invalid HOST:PORT address");

    let state = Arc::new(AppState::new());

    let app = Router::new()
        .route("/", get(root))
        .route("/admin", get(admin_page))
        .route("/api/admin/login", post(admin_login))
        .route("/api/admin/devices", get(admin_devices))
        .route("/api/admin/devices/{peer_id}/alias", post(admin_set_alias))
        .route("/api/admin/devices/{peer_id}", delete(admin_delete_device))
        .route("/api/peers", get(list_peers))
        .route("/api/resolve/{peer_id}", get(resolve_peer))
        .route("/ws/signal/{peer_id}", get(ws_signal_handler))
        .route("/ws/relay-stream/{session_id}", get(ws_stream_handler))
        .layer(CorsLayer::permissive())
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("Failed to bind relay server address");

    info!("Vvc Remote Rust Relay Server listening on http://{addr} (Admin Console: /admin)");
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await
    .expect("Server error");
}
