@echo off
title Stop Vvc Remote Server
cd /d "%~dp0"
color 0C

echo Stopping Vvc Remote Relay Server, ngrok, and Cloudflare Tunnel...
taskkill /F /IM ngrok.exe /T 2>nul
taskkill /F /IM cloudflared.exe /T 2>nul
powershell -NoProfile -Command "Get-CimInstance Win32_Process | Where-Object { $_.CommandLine -like '*relay_server*' -or $_.CommandLine -like '*run_ngrok_relay*' -or $_.CommandLine -like '*run_relay.py*' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }" 2>nul
taskkill /F /FI "WINDOWTITLE eq Vvc Remote*" 2>nul

echo.
echo [OK] All server and tunnel processes have been stopped successfully!
echo.
timeout /t 3 >nul
