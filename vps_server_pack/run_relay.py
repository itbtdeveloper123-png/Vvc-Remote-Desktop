"""Vvc Remote Central Relay Server Launcher with Cloudflare Tunnel (VPS Mode)

Runs on any secondary computer 24/7 like a dedicated cloud VPS.
- Automatically handles dependencies and ports.
- Supports both Cloudflare Named Tunnel (Token) and Quick Tunnel (trycloudflare.com).
- Exposes secure HTTPS and WSS endpoints globally.
"""
import sys
import os
import time
import re
import socket
import urllib.request
import subprocess
from pathlib import Path

DIR = Path(__file__).resolve().parent
CLOUDFLARED_EXE = DIR / "cloudflared.exe"
DOWNLOAD_URL = "https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-windows-amd64.exe"
URL_FILE = DIR / "current_tunnel_url.txt"
TOKEN_FILE = DIR / "cloudflare_token.txt"

def find_free_port(preferred_ports=(8000, 8800, 8080)):
    for port in preferred_ports:
        with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
            try:
                s.bind(("127.0.0.1", port))
                return port
            except OSError:
                continue
    # Fallback search
    for port in range(9000, 9100):
        with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
            try:
                s.bind(("127.0.0.1", port))
                return port
            except OSError:
                continue
    return 8000

def ensure_cloudflared():
    if CLOUDFLARED_EXE.exists() and CLOUDFLARED_EXE.stat().st_size > 10_000_000:
        return
    print("\n[*] Downloading Cloudflare Tunnel engine (cloudflared.exe)...")
    print(f"    Source: {DOWNLOAD_URL}")
    def reporthook(count, block_size, total_size):
        if total_size > 0:
            pct = int(count * block_size * 100 / total_size)
            mb = (count * block_size) / (1024 * 1024)
            tot_mb = total_size / (1024 * 1024)
            print(f"    Downloading: {mb:.1f}/{tot_mb:.1f} MB ({pct}%)...", end="\r")
    urllib.request.urlretrieve(DOWNLOAD_URL, str(CLOUDFLARED_EXE), reporthook=reporthook)
    print("\n[OK] cloudflared.exe downloaded successfully!")

def main():
    print("=" * 70)
    print("       VVC REMOTE: CENTRAL CLOUD RELAY SERVER (VPS MODE 24/7)       ")
    print("=" * 70)

    ensure_cloudflared()

    port = find_free_port()
    print(f"\n[1/3] Starting Local Signaling Server on http://127.0.0.1:{port}...")

    relay_py = DIR / "relay_server.py"
    if not relay_py.exists():
        print(f"[!] Error: {relay_py} not found!")
        sys.exit(1)

    server_proc = subprocess.Popen(
        [sys.executable, "-m", "uvicorn", "relay_server:app", "--host", "127.0.0.1", "--port", str(port)],
        cwd=str(DIR),
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL
    )

    # Wait for local server
    server_ready = False
    for _ in range(30):
        try:
            with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
                s.settimeout(0.5)
                if s.connect_ex(("127.0.0.1", port)) == 0:
                    server_ready = True
                    break
        except Exception:
            pass
        time.sleep(0.3)

    if not server_ready:
        print("[!] Warning: Could not detect local port listener, proceeding anyway...")
    else:
        print(f"[OK] Local Signaling Server active on port {port}!")

    # Check for Token
    token = None
    if TOKEN_FILE.exists():
        try:
            content = TOKEN_FILE.read_text(encoding="utf-8").strip()
            if content and not content.startswith("#"):
                token = content
        except Exception:
            pass

    print("\n[2/3] Connecting to Cloudflare Global Edge Network...")
    if token:
        print("      Mode: Permanent Cloudflare Named Tunnel (Token Mode)")
        tunnel_cmd = [str(CLOUDFLARED_EXE), "tunnel", "run", "--token", token]
        tunnel_proc = subprocess.Popen(
            tunnel_cmd,
            stderr=subprocess.PIPE,
            stdout=subprocess.PIPE,
            text=True,
            bufsize=1
        )
        time.sleep(3)
        if tunnel_proc.poll() is not None:
            err = tunnel_proc.stderr.read()
            print(f"\n[!] Tunnel exited with error:\n{err}")
        else:
            print("\n" + "=" * 70)
            print(" [SUCCESS] PERMANENT CLOUDFLARE NAMED TUNNEL IS ONLINE 24/7!")
            print(" [>] Your configured Cloudflare domain is active and handling connections.")
            print(" [>] This link NEVER expires and runs anywhere in the world.")
            print("=" * 70)
    else:
        print("      Mode: Free Cloudflare Quick Tunnel (trycloudflare.com)")
        tunnel_cmd = [str(CLOUDFLARED_EXE), "tunnel", "--url", f"http://127.0.0.1:{port}"]
        tunnel_proc = subprocess.Popen(
            tunnel_cmd,
            stderr=subprocess.PIPE,
            stdout=subprocess.PIPE,
            text=True,
            bufsize=1
        )

        public_url = None
        start_time = time.time()
        while time.time() - start_time < 35:
            line = tunnel_proc.stderr.readline()
            if not line:
                time.sleep(0.1)
                continue
            match = re.search(r"https://[a-zA-Z0-9-]+\.trycloudflare\.com", line)
            if match:
                public_url = match.group(0)
                break

        if public_url:
            print("\n" + "=" * 70)
            print(" [SUCCESS] CLOUDFLARE RELAY SERVER IS ONLINE 24/7 (VPS MODE)!")
            print(f" [>] PUBLIC RELAY URL: {public_url}")
            print("=" * 70)
            print(f"\n -> URL saved to: {URL_FILE}")
            print(" -> Copy this URL and paste it into Vvc Remote Settings -> Central Cloud Relay.")
            try:
                URL_FILE.write_text(public_url, encoding="utf-8")
            except Exception:
                pass
        else:
            print("\n[!] Could not parse public tunnel URL automatically.")
            print("    Please check internet connectivity.")

    print("\n[*] Relay Server is running actively in the background.")
    print("    Press Ctrl+C to stop the server at any time.\n")

    try:
        while True:
            time.sleep(1)
            if server_proc.poll() is not None or tunnel_proc.poll() is not None:
                break
    except KeyboardInterrupt:
        print("\nStopping Cloudflare Tunnel and Relay Server...")
    finally:
        server_proc.terminate()
        tunnel_proc.terminate()

if __name__ == "__main__":
    main()
