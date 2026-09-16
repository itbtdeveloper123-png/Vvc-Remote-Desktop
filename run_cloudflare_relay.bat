@echo off
title Vvc Remote - Cloudflare Tunnel Relay Server (24/7 No Sleep)
cd /d "%~dp0"
echo Starting Vvc Remote Cloudflare Tunnel Relay Server...
python "server\run_cloudflare_relay.py"
pause
