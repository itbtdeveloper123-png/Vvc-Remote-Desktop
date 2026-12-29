@echo off
title Vvc Remote - Permanent Ngrok Relay Server (Link Never Changes)
cd /d "%~dp0"
color 0B

echo ======================================================================
echo    Vvc Remote: Permanent Static Relay Server (Link Never Changes)
echo ======================================================================
echo.

where python >nul 2>nul
if %errorlevel% neq 0 (
    color 0C
    echo [ERROR] Python is not installed or not in PATH!
    pause
    exit /b 1
)

echo [*] Checking dependencies...
python -c "import fastapi, uvicorn, websockets" >nul 2>nul
if %errorlevel% neq 0 (
    echo [*] Installing required packages...
    pip install -r requirements.txt
)

echo [*] Launching Server with Fixed Permanent Domain...
echo.
python run_ngrok_relay.py

pause
