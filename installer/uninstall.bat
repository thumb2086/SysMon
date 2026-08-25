@echo off
setlocal
chcp 65001 >nul 2>&1

echo ====================================
echo SysMon Uninstaller
echo ====================================
echo.

net session >nul 2>&1
if %errorlevel% neq 0 (
    echo [ERROR] Please run as Administrator!
    pause
    exit /b 1
)

set INSTALL_DIR=%LOCALAPPDATA%\SysMon

echo Stopping and removing service...
sc stop SysMon >nul 2>&1
timeout /t 2 /nobreak >nul
sc delete SysMon >nul 2>&1

echo Stopping SysMon GUI if running...
taskkill /IM sysmon.exe /F >nul 2>&1

echo Removing autostart registry entry...
reg delete "HKCU\Software\Microsoft\Windows\CurrentVersion\Run" /v SysMon /f >nul 2>&1
reg delete "HKCU\Software\SysMon" /f >nul 2>&1

if exist "%INSTALL_DIR%" (
    echo Removing files from %INSTALL_DIR%...
    del /Q "%INSTALL_DIR%\sysmon.exe" >nul 2>&1
    del /Q "%INSTALL_DIR%\Uninstall.exe" >nul 2>&1
    del /Q "%INSTALL_DIR%\config.toml" >nul 2>&1
    if exist "%INSTALL_DIR%\data" rmdir /S /Q "%INSTALL_DIR%\data"
    rmdir /Q "%INSTALL_DIR%" >nul 2>&1
)

if exist "%APPDATA%\Microsoft\Windows\Start Menu\Programs\SysMon" (
    echo Removing Start Menu shortcuts...
    rmdir /S /Q "%APPDATA%\Microsoft\Windows\Start Menu\Programs\SysMon"
)

echo.
echo ====================================
echo SysMon has been uninstalled.
echo ====================================
echo.
pause
