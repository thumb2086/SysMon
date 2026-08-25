@echo off
setlocal
chcp 65001 >nul 2>&1

echo ====================================
echo SysMon Service Installer
echo ====================================
echo.

net session >nul 2>&1
if %errorlevel% neq 0 (
    echo [ERROR] Please run as Administrator!
    pause
    exit /b 1
)

if not exist "%~dp0sysmon.exe" (
    echo [ERROR] sysmon.exe not found next to this script.
    pause
    exit /b 1
)

set EXE_PATH=%~dp0sysmon.exe

sc stop SysMon >nul 2>&1
sc delete SysMon >nul 2>&1

echo Creating service...
sc create SysMon binPath= "\"%EXE_PATH%\" --service" start= auto DisplayName= "SysMon"
if %errorlevel% neq 0 (
    echo [ERROR] Failed to create service.
    pause
    exit /b 1
)

sc description SysMon "SysMon system monitor background service (network traffic tracking and alerts)"
sc failure SysMon reset= 86400 actions= restart/5000/restart/10000/restart/30000

echo Starting service...
sc start SysMon

echo.
echo ====================================
echo Service installed successfully!
echo ====================================
echo.
echo The SysMon service now runs in the background
echo and starts automatically with Windows.
echo.
echo To remove: run service_uninstall.bat
echo.
pause
