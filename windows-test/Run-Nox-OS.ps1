# Nox OS 0.1.0 (Umbra) - Interactive Windows Test Launcher (PowerShell)
$ErrorActionPreference = "Stop"
Set-Location -Path $PSScriptRoot

if (-not (Test-Path ".\nox-os.iso")) {
    Write-Host "[INFO] nox-os.iso not found in $PSScriptRoot" -ForegroundColor Yellow
    Write-Host "Download the complete unsplit nox-os.iso from GitHub Releases:" -ForegroundColor Cyan
    Write-Host "  https://github.com/VoltexAI/NoxOsSrcCode/releases/tag/v0.1.0" -ForegroundColor White
    Read-Host "Press Enter to exit"
    exit 1
}

Write-Host ""
Write-Host "============================================================" -ForegroundColor DarkRed
Write-Host "  Nox OS 0.1.0 (Umbra) - Windows Test & Install Menu" -ForegroundColor White
Write-Host "============================================================" -ForegroundColor DarkRed
Write-Host "  [1] Launch Nox VM Manager GUI (Recommended - dynamic screen resize)"
Write-Host "  [2] Boot Nox OS Live Desktop directly (2048 MB RAM, 2 vCPUs)"
Write-Host "  [3] Create 20 GB virtual disk & boot ISO for real disk installation"
Write-Host "  [4] Boot Nox OS Headless Rust Shell (nox-sh serial console)"
Write-Host "  [5] Run Host Diagnostics (WHPX + QEMU check)"
Write-Host "  [6] Install QEMU via winget"
Write-Host ""
$choice = Read-Host "Select an option [1-6] (default 1)"
if ([string]::IsNullOrWhiteSpace($choice)) { $choice = "1" }

switch ($choice) {
    "1" { .\nox-vm.exe gui }
    "2" { .\nox-vm.exe run --iso .\nox-os.iso --ram 2048 --cpus 2 }
    "3" {
        if (-not (Test-Path ".\nox-disk.qcow2")) {
            $qemuImg = Get-Command qemu-img -ErrorAction SilentlyContinue
            if (-not $qemuImg -and (Test-Path "C:\Program Files\qemu\qemu-img.exe")) {
                $qemuImg = "C:\Program Files\qemu\qemu-img.exe"
            }
            if ($qemuImg) {
                & $qemuImg create -f qcow2 .\nox-disk.qcow2 20G
            } else {
                Write-Host "qemu-img not found; opening GUI to create disk or install QEMU." -ForegroundColor Yellow
                .\nox-vm.exe gui
                exit 0
            }
        }
        .\nox-vm.exe run --iso .\nox-os.iso --disk .\nox-disk.qcow2 --ram 2048 --cpus 2
    }
    "4" { .\nox-vm.exe run --iso .\nox-os.iso --ram 1024 --cpus 2 --headless }
    "5" { .\nox-vm.exe doctor; Read-Host "Press Enter to close" }
    "6" { winget install --id SoftwareFreedomConservancy.QEMU -e; Read-Host "Done. Press Enter to close" }
    default { .\nox-vm.exe gui }
}
