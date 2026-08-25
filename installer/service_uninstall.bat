@echo off
setlocal
chcp 65001 >nul 2>&1

echo ====================================
echo SysMon Service Uninstaller
echo ====================================
echo.

net session >nul 2>&1
if %errorlevel% neq 0 (
    echo [ERROR] Please run as Administrator!
    pause
    exit /b 1
)

echo Stopping service...
sc stop SysMon >nul 2>&1

timeout /t 2 /nobreak >nul

echo Deleting service...
sc delete SysMon
if %errorlevel% equ 1060 (
    echo Service was not installed.
) else if %errorlevel% neq 0 (
    echo [WARN] sc delete returned code %errorlevel%
)

echo.
echo ====================================
echo Service removed.
echo ====================================
echo.
pause
