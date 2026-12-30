use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use futures_util::{SinkExt, StreamExt};
use serde::Serialize;
use serde_json::{json, Value};
use tokio::sync::{mpsc, oneshot};
use tokio_tungstenite::{
    connect_async,
    tungstenite::{client::IntoClientRequest, Message},
};

use crate::capture::{EncodedFrame, ScreenCapturer};
use crate::h264_encoder::H264Encoder;
use crate::input::handle_input_message;
use crate::store::{generate_pin, PersistedData};

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

pub fn format_peer_id(id: &str) -> String {
    let d: String = id.chars().filter(|c| c.is_ascii_digit()).collect();
    if d.len() == 9 {
        format!("{} {} {}", &d[0..3], &d[3..6], &d[6..9])
    } else {
        d
    }
}

fn to_ws_base(http_url: &str) -> String {
    let u = http_url.trim().trim_end_matches('/');
    if let Some(rest) = u.strip_prefix("https://") {
        format!("wss://{rest}")
    } else if let Some(rest) = u.strip_prefix("http://") {
        format!("ws://{rest}")
    } else if u.starts_with("wss://") || u.starts_with("ws://") {
        u.to_string()
    } else {
        format!("wss://{u}")
    }
}

fn make_ws_request(url: &str) -> Option<tokio_tungstenite::tungstenite::http::Request<()>> {
    let mut req = url.into_client_request().ok()?;
    req.headers_mut().insert(
        "ngrok-skip-browser-warning",
        "true".parse().expect("valid header"),
    );
    Some(req)
}

#[derive(Clone, Serialize)]
pub struct IncomingRequest {
    pub request_id: String,
    pub peer_id: String,
    pub client_ip: String,
    pub created_at: u64,
}

#[derive(Clone)]
pub struct AppRuntime {
    pub peer_id: String,
    pub hostname: String,
    pub host_token: String,
    pub pin: Arc<Mutex<String>>,
    pub data: Arc<Mutex<PersistedData>>,
    pub relay_url: Arc<Mutex<String>>,
    pub relay_connected: Arc<AtomicBool>,
    pub auto_accept: Arc<AtomicBool>,
    pub allow_mouse: Arc<AtomicBool>,
    pub allow_keyboard: Arc<AtomicBool>,
    pub target_fps: Arc<AtomicU32>,
    pub jpeg_quality: Arc<AtomicU8>,
    pub active_streams: Arc<AtomicU32>,
    pub incoming_requests: Arc<Mutex<Vec<IncomingRequest>>>,
    pub pending_responses: Arc<Mutex<HashMap<String, oneshot::Sender<Value>>>>,
    pub signal_tx: Arc<Mutex<Option<mpsc::UnboundedSender<String>>>>,
    pub reconnect_tx: mpsc::UnboundedSender<()>,
    pub direct_port: Arc<AtomicU32>,
    pub direct_url_base: Arc<Mutex<Option<String>>>,
    pub direct_sessions: Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>,
}

fn detect_direct_host_ip() -> Option<String> {
    // Prefer Tailscale IPv4 (100.x.y.z) for 1-hop global P2P across Tailnet!
    if let Ok(out) = std::process::Command::new("tailscale")
        .args(["ip", "-4"])
        .output()
    {
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if let Some(first) = s.lines().next() {
                let ip = first.trim();
                if ip.starts_with("100.") {
                    return Some(ip.to_string());
                }
            }
        }
    }
    // Fallback to primary LAN IP
    std::net::UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| {
            s.connect("8.8.8.8:80")?;
            Ok(s.local_addr()?.ip().to_string())
        })
        .ok()
        .filter(|ip| !ip.starts_with("127."))
}

fn start_direct_p2p_server(rt: AppRuntime) {
    tokio::spawn(async move {
        use axum::{
            extract::{ws::WebSocketUpgrade, Path as AxumPath, State},
            response::IntoResponse,
            routing::get,
            Router,
        };
        use std::net::SocketAddr;

        let addr = SocketAddr::from(([0, 0, 0, 0], 8810));
        let listener = match tokio::net::TcpListener::bind(addr).await {
            Ok(l) => l,
            Err(_) => match tokio::net::TcpListener::bind(SocketAddr::from(([0, 0, 0, 0], 0))).await
            {
                Ok(l) => l,
                Err(_) => return,
            },
        };
        let port = match listener.local_addr() {
            Ok(a) => a.port(),
            Err(_) => return,
        };
        rt.direct_port.store(port as u32, Ordering::Relaxed);
        if let Some(ip) = detect_direct_host_ip() {
            *rt.direct_url_base.lock().unwrap() = Some(format!("ws://{ip}:{port}"));
        }

        async fn direct_ws_handler(
            ws: WebSocketUpgrade,
            State(rt): State<AppRuntime>,
            AxumPath(session_id): AxumPath<String>,
        ) -> impl IntoResponse {
            ws.on_upgrade(move |socket| async move {
                // Mark session as active on Direct P2P so any Relay loop for the same sid stops immediately
                let cancel_flag = rt
                    .direct_sessions
                    .lock()
                    .unwrap()
                    .remove(&session_id);
                if let Some(flag) = cancel_flag {
                    flag.store(true, Ordering::Relaxed);
                }
                handle_direct_axum_stream(socket, rt).await;
            })
        }

        let app = Router::new()
            .route("/ws/direct-stream/{session_id}", get(direct_ws_handler))
            .with_state(rt);
        let _ = axum::serve(listener, app).await;
    });
}

async fn handle_direct_axum_stream(socket: axum::extract::ws::WebSocket, runtime: AppRuntime) {
    use axum::extract::ws::Message as AMsg;

    runtime.active_streams.fetch_add(1, Ordering::Relaxed);
    let (mut ws_tx, mut ws_rx) = socket.split();
    let (pong_tx, mut pong_rx) = mpsc::unbounded_channel::<String>();
    let stop_flag = Arc::new(AtomicBool::new(false));
    let stop_rx = stop_flag.clone();
    let rt_rx = runtime.clone();

    let rx_task = tokio::spawn(async move {
        while let Some(Ok(msg)) = ws_rx.next().await {
            match msg {
                AMsg::Text(text) => {
                    if let Ok(data) = serde_json::from_str::<Value>(&text) {
                        if data.get("type").and_then(|v| v.as_str()) == Some("ping") {
                            let pong = json!({
                                "type": "pong",
                                "clientTime": data.get("time").cloned().unwrap_or(Value::Null)
                            });
                            let _ = pong_tx.send(pong.to_string());
                        } else {
                            let am = rt_rx.allow_mouse.load(Ordering::Relaxed);
                            let ak = rt_rx.allow_keyboard.load(Ordering::Relaxed);
                            handle_input_message(&data, am, ak);
                        }
                    }
                }
                AMsg::Close(_) => break,
                _ => {}
            }
        }
        stop_rx.store(true, Ordering::Relaxed);
    });

    let latest_frame: Arc<Mutex<Option<Vec<u8>>>> = Arc::new(Mutex::new(None));
    let frame_notify = Arc::new(tokio::sync::Notify::new());
    let frame_in_flight = Arc::new(AtomicBool::new(false));
    spawn_capture_thread(
        runtime.clone(),
        stop_flag.clone(),
        latest_frame.clone(),
        frame_notify.clone(),
        frame_in_flight.clone(),
    );

    while !stop_flag.load(Ordering::Relaxed) {
        tokio::select! {
            maybe_pong = pong_rx.recv() => {
                if let Some(pong_str) = maybe_pong {
                    if ws_tx.send(AMsg::Text(pong_str.into())).await.is_err() {
                        stop_flag.store(true, Ordering::Relaxed);
                        break;
                    }
                }
            }
            _ = frame_notify.notified() => {
                let pkt_opt = latest_frame.lock().unwrap().take();
                if let Some(pkt) = pkt_opt {
                    let res = ws_tx.send(AMsg::Binary(pkt.into())).await;
                    frame_in_flight.store(false, Ordering::Relaxed);
                    if res.is_err() {
                        stop_flag.store(true, Ordering::Relaxed);
                        break;
                    }
                } else {
                    frame_in_flight.store(false, Ordering::Relaxed);
                }
            }
            _ = tokio::time::sleep(Duration::from_millis(250)) => {}
        }
    }

    rx_task.abort();
    runtime.active_streams.fetch_sub(1, Ordering::Relaxed);
}

fn spawn_capture_thread(
    cap_rt: AppRuntime,
    cap_stop: Arc<AtomicBool>,
    cap_frame: Arc<Mutex<Option<Vec<u8>>>>,
    cap_notify: Arc<tokio::sync::Notify>,
    cap_in_flight: Arc<AtomicBool>,
) {
    std::thread::Builder::new()
        .name("vvc-capture".to_string())
        .spawn(move || {
            let mut capturer = ScreenCapturer::new();
            let mut h264: Option<H264Encoder> = None;
            let mut h264_failed_count = 0u32;
            let mut last_motion = Instant::now();
            let mut last_h264_keep = Instant::now() - Duration::from_secs(10);
            let mut first_frame = true;
            let mut needs_sharp_refresh = false;

            while !cap_stop.load(Ordering::Relaxed) {
                if cap_in_flight.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(2));
                    continue;
                }
                let t0 = Instant::now();
                let fps = cap_rt.target_fps.load(Ordering::Relaxed).clamp(20, 60);
                let interval = Duration::from_secs_f64(1.0 / fps as f64);

                if h264_failed_count < 3 {
                    if let Some((bgra, sw, sh, is_new)) = capturer.capture_raw_bgra() {
                        let need_reinit = h264
                            .as_ref()
                            .map(|enc| enc.dims() != (sw & !1, sh & !1))
                            .unwrap_or(true);
                        if need_reinit {
                            h264 = H264Encoder::try_new(sw, sh, fps);
                            if h264.is_none() {
                                h264_failed_count = 3;
                            }
                        }
                        if let Some(ref mut enc) = h264 {
                            let keepalive =
                                last_h264_keep.elapsed() >= Duration::from_millis(1200);
                            if is_new || first_frame || keepalive {
                                if let Some(pkt) = enc.encode_packet(bgra, sw, sh) {
                                    first_frame = false;
                                    last_h264_keep = Instant::now();
                                    cap_in_flight.store(true, Ordering::Relaxed);
                                    *cap_frame.lock().unwrap() = Some(pkt);
                                    cap_notify.notify_one();
                                    let elapsed = t0.elapsed();
                                    if elapsed < interval {
                                        std::thread::sleep(interval - elapsed);
                                    }
                                    continue;
                                } else {
                                    h264_failed_count += 1;
                                }
                            } else {
                                let elapsed = t0.elapsed();
                                if elapsed < interval {
                                    std::thread::sleep(interval - elapsed);
                                }
                                continue;
                            }
                        }
                    }
                }

                let do_sharp_refresh =
                    needs_sharp_refresh && last_motion.elapsed().as_millis() >= 350;
                let force_full = first_frame || do_sharp_refresh;
                let user_q = cap_rt.jpeg_quality.load(Ordering::Relaxed).clamp(60, 90);
                let quality = if do_sharp_refresh { 92 } else { user_q };

                if let Some(frame) = capturer.capture_delta(quality, force_full) {
                    let pkt = match frame {
                        EncodedFrame::Full { packet } => {
                            if do_sharp_refresh {
                                needs_sharp_refresh = false;
                            }
                            packet
                        }
                        EncodedFrame::Delta { packet } => {
                            last_motion = Instant::now();
                            needs_sharp_refresh = true;
                            packet
                        }
                    };
                    first_frame = false;
                    cap_in_flight.store(true, Ordering::Relaxed);
                    *cap_frame.lock().unwrap() = Some(pkt);
                    cap_notify.notify_one();
                }

                let elapsed = t0.elapsed();
                if elapsed < interval {
                    std::thread::sleep(interval - elapsed);
                }
            }
        })
        .ok();
}

impl AppRuntime {
    pub fn start(initial: PersistedData) -> Self {
        let (reconnect_tx, mut reconnect_rx) = mpsc::unbounded_channel::<()>();
        let hostname = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Windows PC".to_string());
        let host_token = format!("rust_{:x}_{:x}", rand::random::<u64>(), now_ms());

        let rt = Self {
            peer_id: initial.peer_id.clone(),
            hostname,
            host_token,
            pin: Arc::new(Mutex::new(generate_pin())),
            relay_url: Arc::new(Mutex::new(initial.relay_url.clone())),
            auto_accept: Arc::new(AtomicBool::new(initial.auto_accept)),
            allow_mouse: Arc::new(AtomicBool::new(initial.allow_mouse)),
            allow_keyboard: Arc::new(AtomicBool::new(initial.allow_keyboard)),
            target_fps: Arc::new(AtomicU32::new(initial.target_fps)),
            jpeg_quality: Arc::new(AtomicU8::new(initial.jpeg_quality)),
            data: Arc::new(Mutex::new(initial)),
            relay_connected: Arc::new(AtomicBool::new(false)),
            active_streams: Arc::new(AtomicU32::new(0)),
            incoming_requests: Arc::new(Mutex::new(Vec::new())),
            pending_responses: Arc::new(Mutex::new(HashMap::new())),
            signal_tx: Arc::new(Mutex::new(None)),
            reconnect_tx,
            direct_port: Arc::new(AtomicU32::new(0)),
            direct_url_base: Arc::new(Mutex::new(None)),
            direct_sessions: Arc::new(Mutex::new(HashMap::new())),
        };

        start_direct_p2p_server(rt.clone());

        let me = rt.clone();
        tokio::spawn(async move {
            let mut backoff = 2u64;
            loop {
                let relay_url = me.relay_url.lock().unwrap().clone();
                let ws_base = to_ws_base(&relay_url);
                let display_name = {
                    let g = me.data.lock().unwrap();
                    let n = g.account_name.trim();
                    if !n.is_empty() {
                        format!("{n} ({})", me.hostname)
                    } else {
                        me.hostname.clone()
                    }
                };
                let host_enc: String = display_name
                    .chars()
                    .map(|c| {
                        if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                            c
                        } else {
                            '_'
                        }
                    })
                    .collect();
                let signal_url = format!("{ws_base}/ws/signal/{}?hostname={host_enc}", me.peer_id);

                let Some(req) = make_ws_request(&signal_url) else {
                    me.relay_connected.store(false, Ordering::Relaxed);
                    tokio::time::sleep(Duration::from_secs(3)).await;
                    continue;
                };

                let conn = connect_async(req).await;
                let Ok((ws_stream, _)) = conn else {
                    me.relay_connected.store(false, Ordering::Relaxed);
                    *me.signal_tx.lock().unwrap() = None;
                    tokio::select! {
                        _ = tokio::time::sleep(Duration::from_secs(backoff)) => {}
                        _ = reconnect_rx.recv() => { backoff = 1; }
                    }
                    backoff = (backoff * 2).min(15);
                    continue;
                };

                backoff = 2;
                me.relay_connected.store(true, Ordering::Relaxed);

                let (mut ws_tx, mut ws_rx) = ws_stream.split();
                let (out_tx, mut out_rx) = mpsc::unbounded_channel::<String>();
                *me.signal_tx.lock().unwrap() = Some(out_tx.clone());

                let mut ping_interval = tokio::time::interval(Duration::from_secs(15));
                ping_interval.tick().await;

                loop {
                    tokio::select! {
                        _ = ping_interval.tick() => {
                            let ping = json!({"type": "ping", "time": now_ms()}).to_string();
                            if ws_tx.send(Message::Text(ping.into())).await.is_err() {
                                break;
                            }
                        }
                        _ = reconnect_rx.recv() => {
                            let _ = ws_tx.close().await;
                            break;
                        }
                        maybe_out = out_rx.recv() => {
                            let Some(text) = maybe_out else { break; };
                            if ws_tx.send(Message::Text(text.into())).await.is_err() {
                                break;
                            }
                        }
                        maybe_msg = ws_rx.next() => {
                            let Some(Ok(msg)) = maybe_msg else { break; };
                            let Message::Text(text) = msg else { continue; };
                            let Ok(data) = serde_json::from_str::<Value>(&text) else { continue; };
                            let mtype = data.get("type").and_then(|v| v.as_str()).unwrap_or("");
                            match mtype {
                                "connect_request" => {
                                    let from = data.get("from").and_then(|v| v.as_str()).unwrap_or("").to_string();
                                    let req_id = data.get("request_id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                                    // Unattended mode: always accept immediately with zero approval popup.
                                    let sid = format!("sess_{}", now_ms());
                                    let direct_url = me
                                        .direct_url_base
                                        .lock()
                                        .unwrap()
                                        .as_ref()
                                        .map(|b| format!("{b}/ws/direct-stream/{sid}"));
                                    let mut resp_obj = json!({
                                        "type": "connect_response",
                                        "to": from,
                                        "request_id": req_id,
                                        "status": "accepted",
                                        "session_id": sid,
                                        "auto_accepted": true
                                    });
                                    if let Some(du) = direct_url {
                                        resp_obj["direct_url"] = Value::String(du);
                                    }
                                    let _ = out_tx.send(resp_obj.to_string());
                                    // Wait briefly to see if the client connects over Direct P2P (1-hop);
                                    // if not, seamlessly fall back to Relay stream.
                                    let relay_cancel = Arc::new(AtomicBool::new(false));
                                    me.direct_sessions
                                        .lock()
                                        .unwrap()
                                        .insert(sid.clone(), relay_cancel.clone());
                                    let me_fb = me.clone();
                                    let wb_fb = ws_base.clone();
                                    let sid_fb = sid.clone();
                                    tokio::spawn(async move {
                                        tokio::time::sleep(Duration::from_millis(1600)).await;
                                        if !relay_cancel.load(Ordering::Relaxed) {
                                            me_fb.direct_sessions.lock().unwrap().remove(&sid_fb);
                                            spawn_host_stream(me_fb, wb_fb, sid_fb, relay_cancel);
                                        }
                                    });
                                }
                                "connect_response" => {
                                    if let Some(req_id) = data.get("request_id").and_then(|v| v.as_str()) {
                                        if let Some(tx) = me.pending_responses.lock().unwrap().remove(req_id) {
                                            let _ = tx.send(data);
                                        }
                                    }
                                }
                                "peer_offline" => {
                                    let target = data.get("target").and_then(|v| v.as_str()).unwrap_or("");
                                    let mut pending = me.pending_responses.lock().unwrap();
                                    for (_, tx) in pending.drain() {
                                        let _ = tx.send(json!({
                                            "success": false,
                                            "status": "offline",
                                            "message": format!("Partner address '{target}' is currently offline or unreachable.")
                                        }));
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }

                me.relay_connected.store(false, Ordering::Relaxed);
                *me.signal_tx.lock().unwrap() = None;
            }
        });

        rt
    }

    pub fn respond_incoming(&self, request_id: &str, accept: bool) -> Option<String> {
        let mut queue = self.incoming_requests.lock().unwrap();
        let idx = queue.iter().position(|r| r.request_id == request_id)?;
        let req = queue.remove(idx);
        drop(queue);

        let tx_opt = self.signal_tx.lock().unwrap().clone();
        if let Some(tx) = tx_opt {
            if accept {
                let sid = format!("sess_{}", now_ms());
                let resp = json!({
                    "type": "connect_response",
                    "to": req.peer_id,
                    "request_id": req.request_id,
                    "status": "accepted",
                    "session_id": sid
                })
                .to_string();
                let _ = tx.send(resp);
                let ws_base = to_ws_base(&self.relay_url.lock().unwrap());
                spawn_host_stream(self.clone(), ws_base, sid.clone(), Arc::new(AtomicBool::new(false)));
                return Some(sid);
            } else {
                let resp = json!({
                    "type": "connect_response",
                    "to": req.peer_id,
                    "request_id": req.request_id,
                    "status": "rejected"
                })
                .to_string();
                let _ = tx.send(resp);
            }
        }
        None
    }

    pub async fn request_remote_connect(&self, target_id: &str) -> Value {
        let clean_target: String = target_id.chars().filter(|c| c.is_ascii_digit()).collect();
        if clean_target.is_empty() {
            return json!({"success": false, "message": "Invalid target peer ID"});
        }
        let req_id = format!("req_{}", now_ms());
        let (tx, rx) = oneshot::channel();
        self.pending_responses.lock().unwrap().insert(req_id.clone(), tx);

        let sent = {
            let sig = self.signal_tx.lock().unwrap().clone();
            if let Some(sig_tx) = sig {
                let payload = json!({
                    "type": "connect_request",
                    "to": clean_target,
                    "request_id": req_id
                })
                .to_string();
                sig_tx.send(payload).is_ok()
            } else {
                false
            }
        };

        if !sent {
            self.pending_responses.lock().unwrap().remove(&req_id);
            return json!({
                "success": false,
                "message": "Not connected to Central Relay Server (or Server Offline)"
            });
        }

        match tokio::time::timeout(Duration::from_secs(55), rx).await {
            Ok(Ok(data)) => data,
            _ => {
                self.pending_responses.lock().unwrap().remove(&req_id);
                json!({
                    "success": false,
                    "message": "Connection request timed out (partner did not respond in time)"
                })
            }
        }
    }
}

fn spawn_host_stream(
    runtime: AppRuntime,
    ws_base: String,
    session_id: String,
    stop_flag: Arc<AtomicBool>,
) {
    tokio::spawn(async move {
        let url = format!("{ws_base}/ws/relay-stream/{session_id}?role=host");
        let Some(req) = make_ws_request(&url) else {
            return;
        };
        let Ok((ws_stream, _)) = connect_async(req).await else {
            return;
        };

        runtime.active_streams.fetch_add(1, Ordering::Relaxed);
        let (mut ws_tx, mut ws_rx) = ws_stream.split();
        let (pong_tx, mut pong_rx) = mpsc::unbounded_channel::<String>();
        let stop_rx = stop_flag.clone();
        let rt_rx = runtime.clone();

        let rx_task = tokio::spawn(async move {
            while let Some(Ok(msg)) = ws_rx.next().await {
                if let Message::Text(text) = msg {
                    if let Ok(data) = serde_json::from_str::<Value>(&text) {
                        if data.get("type").and_then(|v| v.as_str()) == Some("ping") {
                            let pong = json!({
                                "type": "pong",
                                "clientTime": data.get("time").cloned().unwrap_or(Value::Null)
                            });
                            let _ = pong_tx.send(pong.to_string());
                        } else {
                            let am = rt_rx.allow_mouse.load(Ordering::Relaxed);
                            let ak = rt_rx.allow_keyboard.load(Ordering::Relaxed);
                            handle_input_message(&data, am, ak);
                        }
                    }
                } else if matches!(msg, Message::Close(_)) {
                    break;
                }
            }
            stop_rx.store(true, Ordering::Relaxed);
        });

        let latest_frame: Arc<Mutex<Option<Vec<u8>>>> = Arc::new(Mutex::new(None));
        let frame_notify = Arc::new(tokio::sync::Notify::new());
        let frame_in_flight = Arc::new(AtomicBool::new(false));
        spawn_capture_thread(
            runtime.clone(),
            stop_flag.clone(),
            latest_frame.clone(),
            frame_notify.clone(),
            frame_in_flight.clone(),
        );

        while !stop_flag.load(Ordering::Relaxed) {
            tokio::select! {
                maybe_pong = pong_rx.recv() => {
                    if let Some(pong_str) = maybe_pong {
                        if ws_tx.send(Message::Text(pong_str.into())).await.is_err() {
                            stop_flag.store(true, Ordering::Relaxed);
                            break;
                        }
                    }
                }
                _ = frame_notify.notified() => {
                    let pkt_opt = latest_frame.lock().unwrap().take();
                    if let Some(pkt) = pkt_opt {
                        let send_res = ws_tx.send(Message::Binary(pkt.into())).await;
                        frame_in_flight.store(false, Ordering::Relaxed);
                        if send_res.is_err() {
                            stop_flag.store(true, Ordering::Relaxed);
                            break;
                        }
                    } else {
                        frame_in_flight.store(false, Ordering::Relaxed);
                    }
                }
                _ = tokio::time::sleep(Duration::from_millis(250)) => {}
            }
        }

        rx_task.abort();
        runtime.active_streams.fetch_sub(1, Ordering::Relaxed);
    });
}
