# Nox OS 0.1.0 (Umbra) - Interactive Windows Test Launcher (PowerShell)
$ErrorActionPreference = "Stop"
Set-Location -Path $PSScriptRoot

function Ensure-NoxIso {
    if (Test-Path ".\nox-os.iso") {
        return
    }
    Write-Host "[1/2] Assembling nox-os.iso from iso-parts..." -ForegroundColor Cyan
    $parts = Get-ChildItem -Path ".\iso-parts\nox-os.iso.part*" | Sort-Object Name
    if ($parts.Count -eq 0) {
        throw "No ISO parts found in .\iso-parts\"
    }
    $out = [System.IO.File]::Create((Join-Path $PSScriptRoot "nox-os.iso"))
    try {
        foreach ($p in $parts) {
            $in = [System.IO.File]::OpenRead($p.FullName)
            try { $in.CopyTo($out) } finally { $in.Dispose() }
        }
    } finally {
        $out.Dispose()
    }
    if (Test-Path ".\iso-parts\nox-os.iso.sha256") {
        $expected = (Get-Content ".\iso-parts\nox-os.iso.sha256" -Raw).Trim().ToLower()
        $actual = (Get-FileHash -Algorithm SHA256 ".\nox-os.iso").Hash.ToLower()
        if ($actual -ne $expected) {
            throw "SHA-256 mismatch! Expected $expected, got $actual"
        }
        Write-Host "[OK] nox-os.iso assembled and SHA-256 verified ($actual)" -ForegroundColor Green
    }
}

Ensure-NoxIso

Write-Host ""
Write-Host "============================================================" -ForegroundColor DarkCyan
Write-Host "  Nox OS 0.1.0 (Umbra) - Windows Test Menu" -ForegroundColor Green
Write-Host "============================================================" -ForegroundColor DarkCyan
Write-Host "  [1] Launch Nox VM Manager GUI (Recommended)"
Write-Host "  [2] Boot Nox OS Graphical Desktop directly (2048 MB RAM, 2 vCPUs)"
Write-Host "  [3] Boot Nox OS Headless Rust Shell (nox-sh serial console)"
Write-Host "  [4] Test Native Windows WHPX MicroVM Engine (direct kernel)"
Write-Host "  [5] Run Host Diagnostics (WHPX + QEMU check)"
Write-Host "  [6] Install QEMU via winget"
Write-Host ""
$choice = Read-Host "Select an option [1-6] (default 1)"
if ([string]::IsNullOrWhiteSpace($choice)) { $choice = "1" }

switch ($choice) {
    "1" { .\nox-vm.exe gui }
    "2" { .\nox-vm.exe run --iso .\nox-os.iso --ram 2048 --cpus 2 }
    "3" { .\nox-vm.exe run --iso .\nox-os.iso --ram 1024 --cpus 2 --headless }
    "4" { .\nox-vm.exe run --kernel .\vmlinuz-nox --initrd .\initrd-nox.img --engine native --headless }
    "5" { .\nox-vm.exe doctor; Read-Host "Press Enter to close" }
    "6" { winget install --id SoftwareFreedomConservancy.QEMU -e; Read-Host "Done. Press Enter to close" }
    default { .\nox-vm.exe gui }
}
