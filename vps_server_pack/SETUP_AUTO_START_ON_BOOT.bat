@echo off
title Setup Auto-Start on Windows Boot (Permanent 24/7)
cd /d "%~dp0"
color 0B

echo ======================================================================
echo    Configure Vvc Remote Server to Start Automatically on Boot (24/7)
echo ======================================================================
echo.

set SCRIPT_DIR=%~dp0
set VBS_TARGET=%SCRIPT_DIR%RUN_PERMANENT_BACKGROUND_24_7.vbs
set SHORTCUT_PATH=%APPDATA%\Microsoft\Windows\Start Menu\Programs\Startup\VvcRemotePermanentServer.lnk

powershell -Command "$ws = New-Object -ComObject WScript.Shell; $s = $ws.CreateShortcut('%SHORTCUT_PATH%'); $s.TargetPath = '%VBS_TARGET%'; $s.WorkingDirectory = '%SCRIPT_DIR%'; $s.Save()"

if %errorlevel% equ 0 (
    echo [SUCCESS] Auto-start shortcut created successfully!
    echo.
    echo Target: %VBS_TARGET%
    echo Startup: %SHORTCUT_PATH%
    echo.
    echo The Vvc Remote Permanent Server (https://uncombable-tari-brawly.ngrok-free.dev)
    echo will now automatically start in the background whenever this computer powers on.
) else (
    echo [ERROR] Failed to create startup shortcut.
)

echo.
pause
