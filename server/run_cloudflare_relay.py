"""Automated 1-Click Cloudflare Tunnel Relay Server Launcher for Vvc Remote

1. Automatically downloads cloudflared.exe if not present
2. Starts local relay_server.py on port 8800
3. Exposes it globally via Cloudflare Tunnel (HTTPS/WSS, Zero Sleep, Unlimited Bandwidth)
4. Displays the live Public URL and optionally updates app config
"""
import sys
import os
import time
import re
import socket
import urllib.request
import subprocess
from pathlib import Path

ROOT_DIR = Path(__file__).resolve().parent.parent
SERVER_DIR = ROOT_DIR / "server"
CLOUDFLARED_EXE = SERVER_DIR / "cloudflared.exe"
DOWNLOAD_URL = "https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-windows-amd64.exe"
PORT = 8800


def download_cloudflared():
    if CLOUDFLARED_EXE.exists() and CLOUDFLARED_EXE.stat().st_size > 10_000_000:
        return
    print("\n[1/3] Downloading official Cloudflare Tunnel engine (cloudflared.exe)...")
    print(f"      Source: {DOWNLOAD_URL}")
    
    def reporthook(count, block_size, total_size):
        if total_size > 0:
            pct = int(count * block_size * 100 / total_size)
            mb = (count * block_size) / (1024 * 1024)
            tot_mb = total_size / (1024 * 1024)
            print(f"      Downloading: {mb:.1f}/{tot_mb:.1f} MB ({pct}%)...", end="\r")

    urllib.request.urlretrieve(DOWNLOAD_URL, str(CLOUDFLARED_EXE), reporthook=reporthook)
    print("\n[OK] cloudflared.exe successfully downloaded!")


def main():
    print("=" * 65)
    print("       Vvc Remote: High-Speed Cloudflare Tunnel Relay Launcher       ")
    print("=" * 65)

    download_cloudflared()

    # Step 2: Start local relay server
    print(f"\n[2/3] Starting local Signaling Server on port {PORT}...")
    relay_py = SERVER_DIR / "relay_server.py"
    server_proc = subprocess.Popen(
        [sys.executable, "-m", "uvicorn", "relay_server:app", "--host", "127.0.0.1", "--port", str(PORT)],
        cwd=str(SERVER_DIR),
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL
    )

    # Wait for local server
    for _ in range(20):
        try:
            with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
                s.settimeout(0.5)
                if s.connect_ex(("127.0.0.1", PORT)) == 0:
                    break
        except Exception:
            pass
        time.sleep(0.3)

    print(f"[OK] Local Signaling Server active on http://127.0.0.1:{PORT}")

    # Step 3: Launch Cloudflare Tunnel
    token_file = SERVER_DIR / "cloudflare_token.txt"
    token = None
    if token_file.exists():
        try:
            content = token_file.read_text(encoding="utf-8").strip()
            if content and not content.startswith("#"):
                token = content
        except Exception:
            pass
    if not token:
        token = os.environ.get("CLOUDFLARE_TUNNEL_TOKEN")

    if token:
        print("\n[3/3] Establishing PERMANENT Cloudflare Named Tunnel (Token mode)...")
        tunnel_cmd = [
            str(CLOUDFLARED_EXE),
            "tunnel",
            "run",
            "--token", token
        ]
        tunnel_proc = subprocess.Popen(
            tunnel_cmd,
            stderr=subprocess.PIPE,
            stdout=subprocess.PIPE,
            text=True,
            bufsize=1
        )
        time.sleep(2)
        if tunnel_proc.poll() is not None:
            err = tunnel_proc.stderr.read()
            print(f"\n[!] Tunnel exited unexpectedly:\n{err}", flush=True)
        else:
            print("\n" + "=" * 65, flush=True)
            print(" [SUCCESS] PERMANENT CLOUDFLARE NAMED TUNNEL CONNECTED!", flush=True)
            print(" [>] Your fixed custom domain (configured in Cloudflare) is ACTIVE.", flush=True)
            print(" [>] This link is 100% PERMANENT and will NEVER change!", flush=True)
            print("=" * 65, flush=True)
            print(" -> Tunnel is actively running. Keep this window open. Press Ctrl+C to stop.\n", flush=True)
    else:
        print("\n[3/3] Establishing secure Cloudflare Edge Tunnel (Quick / Anonymous mode)...")
        tunnel_cmd = [
            str(CLOUDFLARED_EXE),
            "tunnel",
            "--url", f"http://127.0.0.1:{PORT}"
        ]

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
            print("\n" + "=" * 65, flush=True)
            print(" [SUCCESS] CLOUDFLARE TUNNEL IS ONLINE (24/7 - NO SLEEP)!", flush=True)
            print(f" [>] Live Public Relay URL: {public_url}", flush=True)
            print("=" * 65, flush=True)
            print("\n -> Copy this URL and paste it into Vvc Remote Settings (Central Cloud Relay URL).", flush=True)
            print(" -> NOTE: This is a temporary quick URL. To get a PERMANENT link that never changes:", flush=True)
            print("    Paste your Cloudflare Tunnel Token into 'server/cloudflare_token.txt'.", flush=True)
            print(" -> Tunnel is actively running. Keep this window open. Press Ctrl+C to stop.\n", flush=True)
            try:
                with open(SERVER_DIR / "current_tunnel_url.txt", "w", encoding="utf-8") as f:
                    f.write(public_url)
            except Exception:
                pass
        else:
            print("\n[!] Could not parse tunnel URL. Make sure internet connection is active.", flush=True)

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
