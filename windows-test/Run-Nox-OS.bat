@echo off
setlocal enabledelayedexpansion
pushd "%~dp0"

title Nox OS 0.1.0 (Umbra) - Modified COSMIC Desktop Windows Launcher
echo ============================================================
echo   Nox OS 0.1.0 (Umbra) - Modified COSMIC Rust Desktop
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
    powershell -NoProfile -ExecutionPolicy Bypass -Command "$parts = Get-ChildItem 'iso-parts\nox-os.iso.part*' | Sort-Object Name; $out = [System.IO.File]::Create((Join-Path (Get-Location) 'nox-os.iso')); try { foreach ($p in $parts) { $in = [System.IO.File]::OpenRead($p.FullName); try { $in.CopyTo($out) } finally { $in.Dispose() } } } finally { $out.Dispose() }"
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
echo Launching Nox VM Manager GUI (2048 MB RAM, VirtIO-GPU for COSMIC Wayland)...
echo   - Click "Install QEMU" inside the window if QEMU is not yet installed.
echo   - Click "Launch Nox OS" to boot straight into Modified COSMIC Desktop!
echo   - Default login inside Nox OS: user "nox" / password "nox" (auto-login enabled)
echo.

start "" ".\nox-vm.exe" gui
popd
exit /b 0
