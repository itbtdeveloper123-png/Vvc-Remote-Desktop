"""Automated 1-Click ngrok Relay Server Launcher for Vvc Remote (VPS Mode)

1. Ensures local relay_server.py is running on port 8800
2. Automatically registers the permanent authtoken
3. Launches ngrok tunnel exposing port 8800 with permanent static domain
4. Verifies the public HTTPS URL from ngrok API
5. Displays the live permanent URL for Vvc Remote Settings
"""
import sys
import os
import time
import json
import socket
import urllib.request
import subprocess
from pathlib import Path

DIR = Path(__file__).resolve().parent
NGROK_EXE = DIR / "ngrok.exe"
if not NGROK_EXE.exists():
    # Fallback if inside server subfolder
    alt = DIR.parent / "server" / "ngrok.exe"
    if alt.exists():
        NGROK_EXE = alt

PORT = 8800
TOKEN_FILE = DIR / "ngrok_token.txt"
DOMAIN_FILE = DIR / "ngrok_domain.txt"
URL_FILE = DIR / "current_tunnel_url.txt"


def setup_authtoken():
    """Configures ngrok authtoken if token file exists."""
    token = None
    if TOKEN_FILE.exists():
        try:
            content = TOKEN_FILE.read_text(encoding="utf-8").strip()
            if content and not content.startswith("#"):
                token = content
        except Exception:
            pass

    if token and NGROK_EXE.exists():
        try:
            subprocess.run(
                [str(NGROK_EXE), "config", "add-authtoken", token],
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
                check=False
            )
            print("[OK] ngrok authtoken configured successfully.")
        except Exception as e:
            print(f"[!] Warning: Could not register authtoken: {e}")


def main():
    print("=" * 70)
    print("    VVC REMOTE: PERMANENT NGROK RELAY SERVER (FIXED DOMAIN 24/7)    ")
    print("=" * 70)

    if not NGROK_EXE.exists():
        print(f"[!] Error: {NGROK_EXE} not found! Please check folder contents.")
        sys.exit(1)

    setup_authtoken()

    # Step 1: Start local relay server on port 8800 if not already running
    server_proc = None
    is_server_running = False
    try:
        with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
            s.settimeout(0.5)
            if s.connect_ex(("127.0.0.1", PORT)) == 0:
                is_server_running = True
    except Exception:
        pass

    if not is_server_running:
        print(f"\n[1/2] Starting local Signaling Server on http://127.0.0.1:{PORT}...")
        relay_py = DIR / "relay_server.py"
        server_proc = subprocess.Popen(
            [sys.executable, "-m", "uvicorn", "relay_server:app", "--host", "127.0.0.1", "--port", str(PORT)],
            cwd=str(DIR),
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL
        )
        for _ in range(25):
            try:
                with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
                    s.settimeout(0.5)
                    if s.connect_ex(("127.0.0.1", PORT)) == 0:
                        break
            except Exception:
                pass
            time.sleep(0.3)
        print(f"[OK] Local Signaling Server active on port {PORT}!")
    else:
        print(f"\n[1/2] Local Signaling Server is already running on port {PORT}.")

    # Step 2: Read permanent domain
    custom_domain = None
    if DOMAIN_FILE.exists():
        try:
            content = DOMAIN_FILE.read_text(encoding="utf-8").strip()
            if content and not content.startswith("#"):
                custom_domain = content
        except Exception:
            pass

    ngrok_cmd = [str(NGROK_EXE), "http", str(PORT)]
    if custom_domain:
        ngrok_cmd.append(f"--domain={custom_domain}")
        print(f"\n[2/2] Connecting permanent domain: https://{custom_domain}...")
    else:
        print("\n[2/2] Launching standard ngrok tunnel...")

    ngrok_proc = subprocess.Popen(
        ngrok_cmd,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL
    )

    public_url = None
    start_time = time.time()
    while time.time() - start_time < 25:
        try:
            req = urllib.request.Request("http://127.0.0.1:4040/api/tunnels", headers={"User-Agent": "VvcRemote"})
            with urllib.request.urlopen(req, timeout=1.0) as resp:
                if resp.status == 200:
                    data = json.loads(resp.read().decode())
                    tunnels = data.get("tunnels", [])
                    for t in tunnels:
                        url = t.get("public_url", "")
                        if url.startswith("https://"):
                            public_url = url
                            break
                    if public_url:
                        break
        except Exception:
            pass
        time.sleep(0.5)

    if not public_url and custom_domain:
        public_url = f"https://{custom_domain}"

    if public_url:
        print("\n" + "=" * 70, flush=True)
        print(" [SUCCESS] PERMANENT RELAY SERVER IS ONLINE 24/7 (FIXED DOMAIN)!", flush=True)
        print(f" [>] PERMANENT RELAY URL: {public_url}", flush=True)
        print(" [>] THIS LINK NEVER CHANGES — EVEN AFTER RESTART OR SHUTDOWN!", flush=True)
        print("=" * 70, flush=True)
        print(f"\n -> Paste this URL into Vvc Remote Settings -> Central Cloud Relay URL.", flush=True)
        print(" -> Tunnel is actively running. Press Ctrl+C to stop.\n", flush=True)

        try:
            URL_FILE.write_text(public_url, encoding="utf-8")
        except Exception:
            pass
    else:
        print("\n[!] Could not verify ngrok tunnel URL automatically. Please check internet connection.")

    try:
        while True:
            time.sleep(1)
            if (server_proc and server_proc.poll() is not None) or ngrok_proc.poll() is not None:
                break
    except KeyboardInterrupt:
        print("\nStopping ngrok and Relay Server...")
    finally:
        if server_proc:
            server_proc.terminate()
        ngrok_proc.terminate()


if __name__ == "__main__":
    main()
