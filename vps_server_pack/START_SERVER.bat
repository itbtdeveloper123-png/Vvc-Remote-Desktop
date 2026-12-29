@echo off
title Vvc Remote - Central Cloud Relay Server (VPS 24/7)
cd /d "%~dp0"
color 0A

echo ======================================================================
echo           Vvc Remote: Central Cloud Relay Server (VPS Mode)
echo ======================================================================
echo.

where python >nul 2>nul
if %errorlevel% neq 0 (
    color 0C
    echo [ERROR] Python is not installed or not added to PATH!
    echo Please download and install Python from https://www.python.org/downloads/
    echo Remember to check "Add Python to PATH" during installation.
    echo.
    pause
    exit /b 1
)

echo [*] Checking Python dependencies...
python -c "import fastapi, uvicorn, websockets" >nul 2>nul
if %errorlevel% neq 0 (
    echo [*] Installing required packages (FastAPI, Uvicorn, WebSockets)...
    pip install -r requirements.txt
    if %errorlevel% neq 0 (
        color 0C
        echo [ERROR] Failed to install dependencies.
        pause
        exit /b 1
    )
)

echo [*] Launching Server & Cloudflare Tunnel...
echo.
python run_relay.py

pause
