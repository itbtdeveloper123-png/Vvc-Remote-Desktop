@echo off
title Vvc Remote - ngrok Relay Server (24/7 No Sleep)
cd /d "%~dp0"
echo Starting Vvc Remote ngrok Relay Server...
python "server\run_ngrok_relay.py"
pause
