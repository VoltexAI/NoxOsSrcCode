@echo off
setlocal enabledelayedexpansion
pushd "%~dp0"

title Nox OS 0.1.0 (Umbra) - Windows Test Launcher
echo ============================================================
echo   Nox OS 0.1.0 (Umbra) - Windows Test Launcher
echo ============================================================
echo.

if not exist "nox-os.iso" (
    echo [1/2] Assembling nox-os.iso from split parts ^(one-time setup^)...
    if not exist "iso-parts\nox-os.iso.part00" (
        echo [ERROR] Missing iso-parts\nox-os.iso.part00!
        echo Make sure you extracted the entire windows-test folder.
        pause
        exit /b 1
    )
    copy /b "iso-parts\nox-os.iso.part00"+"iso-parts\nox-os.iso.part01"+"iso-parts\nox-os.iso.part02"+"iso-parts\nox-os.iso.part03"+"iso-parts\nox-os.iso.part04"+"iso-parts\nox-os.iso.part05"+"iso-parts\nox-os.iso.part06" "nox-os.iso" >nul
    if errorlevel 1 (
        echo [ERROR] Failed to assemble nox-os.iso.
        pause
        exit /b 1
    )
    echo [OK] Assembled nox-os.iso successfully.
    if exist "iso-parts\nox-os.iso.sha256" (
        for /f "usebackq tokens=1" %%H in ("iso-parts\nox-os.iso.sha256") do set EXPECTED_HASH=%%H
        powershell -NoProfile -Command "$h=(Get-FileHash -Algorithm SHA256 'nox-os.iso').Hash.ToLower(); if ($h -ne '!EXPECTED_HASH!') { Write-Host '[WARN] Checksum mismatch:' $h; exit 1 } else { Write-Host '[OK] SHA-256 verified:' $h }"
    )
    echo.
)

echo [2/2] Checking host virtualization & QEMU...
.\nox-vm.exe doctor
echo.
echo Launching Nox VM Manager GUI...
echo   - Click "Install QEMU" inside the window if QEMU is not yet installed.
echo   - Click "Launch Nox OS" to boot into the Nox Desktop!
echo   - Default login inside Nox OS: user "nox" / password "nox" (auto-login enabled)
echo.

start "" ".\nox-vm.exe" gui
popd
exit /b 0
