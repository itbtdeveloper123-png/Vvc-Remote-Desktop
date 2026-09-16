"""Automated 1-Click ngrok Relay Server Launcher for Vvc Remote

1. Ensures local relay_server.py is running on port 8800
2. Launches ngrok tunnel exposing port 8800
3. Automatically fetches the public HTTPS URL from ngrok API
4. Displays the live permanent URL for Vvc Remote Settings
"""
import sys
import os
import time
import json
import socket
import urllib.request
import subprocess
from pathlib import Path

ROOT_DIR = Path(__file__).resolve().parent.parent
SERVER_DIR = ROOT_DIR / "server"
NGROK_EXE = SERVER_DIR / "ngrok.exe"
PORT = 8800


def main():
    print("=" * 65)
    print("          Vvc Remote: ngrok High-Speed Relay Launcher          ")
    print("=" * 65)

    if not NGROK_EXE.exists():
        print("[!] ngrok.exe not found in server directory.")
        return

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
        print(f"\n[1/2] Starting local Signaling Server on port {PORT}...")
        relay_py = SERVER_DIR / "relay_server.py"
        server_proc = subprocess.Popen(
            [sys.executable, "-m", "uvicorn", "relay_server:app", "--host", "127.0.0.1", "--port", str(PORT)],
            cwd=str(SERVER_DIR),
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL
        )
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
    else:
        print(f"\n[1/2] Local Signaling Server is already running on port {PORT}.")

    # Step 2: Check for custom domain config
    domain_file = SERVER_DIR / "ngrok_domain.txt"
    custom_domain = None
    if domain_file.exists():
        try:
            content = domain_file.read_text(encoding="utf-8").strip()
            if content and not content.startswith("#"):
                custom_domain = content
        except Exception:
            pass

    ngrok_cmd = [str(NGROK_EXE), "http", str(PORT)]
    if custom_domain:
        ngrok_cmd.append(f"--domain={custom_domain}")

    print("\n[2/2] Launching ngrok tunnel...")
    ngrok_proc = subprocess.Popen(
        ngrok_cmd,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL
    )

    public_url = None
    start_time = time.time()
    while time.time() - start_time < 20:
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

    if public_url:
        print("\n" + "=" * 65, flush=True)
        print(" [SUCCESS] NGROK RELAY TUNNEL IS ONLINE (24/7)!", flush=True)
        print(f" [>] Live Relay URL: {public_url}", flush=True)
        print("=" * 65, flush=True)
        print(f"\n -> Copy '{public_url}' and paste it into:", flush=True)
        print("    Vvc Remote -> Settings -> Central Cloud Relay URL", flush=True)
        print(" -> Tunnel is actively running. Keep this window open. Press Ctrl+C to stop.\n", flush=True)

        try:
            with open(SERVER_DIR / "current_tunnel_url.txt", "w", encoding="utf-8") as f:
                f.write(public_url)
        except Exception:
            pass
    else:
        print("\n[!] Could not retrieve ngrok tunnel URL. Please check your token or internet connection.", flush=True)

    try:
        while True:
            time.sleep(1)
            if ngrok_proc.poll() is not None:
                break
    except KeyboardInterrupt:
        print("\nStopping ngrok and Relay Server...")
    finally:
        ngrok_proc.terminate()
        if server_proc:
            server_proc.terminate()


if __name__ == "__main__":
    main()
