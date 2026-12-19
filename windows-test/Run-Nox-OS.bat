@echo off
setlocal
pushd "%~dp0"

title Nox OS 0.1.0 (Umbra) - Modified COSMIC Desktop Windows Launcher
echo ============================================================
echo   Nox OS 0.1.0 (Umbra) - Modified COSMIC Rust Desktop
echo ============================================================
echo.

if not exist "nox-os.iso" (
    echo [INFO] nox-os.iso was not found in this folder.
    echo.
    echo Download the complete, single-file nox-os.iso ^(no split parts^) from:
    echo   https://github.com/VoltexAI/NoxOsSrcCode/releases/tag/v0.1.0
    echo.
    echo Place nox-os.iso next to nox-vm.exe ^(or extract NoxOS-0.1.0-Windows-Ready.zip^)
    echo and run this script again.
    echo.
    pause
    exit /b 1
)

echo [OK] Found complete installable ISO: nox-os.iso
echo.
echo Checking host virtualization ^& QEMU...
.\nox-vm.exe doctor
echo.
echo Launching Nox VM Manager GUI:
echo   - Dynamic Resolution: Drag/maximize/fullscreen the QEMU window anytime
echo   - Persistent Install: Click "+ Create 20G Disk", boot Nox OS, and click "Install Nox OS"
echo   - Default login: user "nox" / password "nox" ^(auto-login enabled^)
echo.

start "" ".\nox-vm.exe" gui
popd
exit /b 0
