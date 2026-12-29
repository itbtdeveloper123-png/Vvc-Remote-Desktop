"""Vvc Remote: High-Performance Remote Desktop System Configuration"""
import os
from dataclasses import dataclass, field
from typing import List

def get_default_relay_url() -> str:
    env_url = os.getenv("VVC_RELAY_URL")
    if env_url:
        return env_url.strip()
    try:
        from app.core.database import DB
        db_url = DB.get_setting("relay_url")
        if db_url and db_url.strip():
            return db_url.strip()
    except Exception:
        pass
    try:
        from pathlib import Path
        cur_tunnel = Path(__file__).resolve().parent.parent / "vps_server_pack" / "current_tunnel_url.txt"
        if cur_tunnel.exists():
            val = cur_tunnel.read_text(encoding="utf-8").strip()
            if val.startswith("http"):
                return val
    except Exception:
        pass
    return "https://uncombable-tari-brawly.ngrok-free.dev"

@dataclass
class NetworkConfig:
    host: str = "0.0.0.0"
    port: int = 8000
    central_relay_url: str = field(default_factory=get_default_relay_url)
    ice_servers: List[dict] = field(default_factory=lambda: [
        {"urls": "stun:stun.l.google.com:19302"},
        {"urls": "stun:stun1.l.google.com:19302"},
        {"urls": "stun:stun.cloudflare.com:3478"},
        {"urls": "stun:relay.metered.ca:80"},
        {
            "urls": [
                "turn:relay.metered.ca:80",
                "turn:relay.metered.ca:443",
                "turn:relay.metered.ca:443?transport=tcp"
            ],
            "username": "openrelayproject",
            "credential": "openrelayproject"
        }
    ])

@dataclass
class CaptureConfig:
    target_fps: int = 30
    jpeg_quality: int = 85
    scale_factor: float = 1.0  # 1.0 = native resolution, 0.75 = downscaled for speed
    capture_cursor: bool = True

@dataclass
class SecurityConfig:
    peer_id_length: int = 9
    pin_length: int = 6
    session_timeout_seconds: int = 3600

@dataclass
class AppConfig:
    network: NetworkConfig = field(default_factory=NetworkConfig)
    capture: CaptureConfig = field(default_factory=CaptureConfig)
    security: SecurityConfig = field(default_factory=SecurityConfig)

CONFIG = AppConfig()
