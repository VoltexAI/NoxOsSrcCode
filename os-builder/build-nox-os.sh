#!/usr/bin/env bash
# Builds Nox OS (Ubuntu 24.04 Server base + Rust Platform + Lightweight Desktop)
# Produces:
#   dist/vmlinuz-nox       - Ubuntu Server Linux kernel
#   dist/initrd-nox.img    - Initramfs with VirtIO + Live SquashFS/OverlayFS support
#   dist/nox-os.img        - Bootable ext4 raw disk image (for nox-vm / QEMU / KVM / WHPX)
#   dist/nox-os.iso        - Bootable hybrid BIOS + UEFI Live ISO (for VirtualBox, VMware, QEMU, USB)
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BUILD_DIR="${ROOT_DIR}/build"
STAGE_DIR="${BUILD_DIR}/docker-ctx"
ROOTFS_DIR="${BUILD_DIR}/rootfs"
ISO_DIR="${BUILD_DIR}/iso"
DIST_DIR="${ROOT_DIR}/dist"

echo "━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━"
echo "  ☽ Building Nox OS 0.1.0 (Umbra)"
echo "━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━"

mkdir -p "${STAGE_DIR}/bin" "${DIST_DIR}"

# 1. Build Linux Rust binaries if not already present (or if --rebuild passed)
if [[ "${1:-}" == "--rebuild" ]] || [[ ! -x "${ROOT_DIR}/target/release/nox-init" ]]; then
    echo "[1/6] Compiling Nox OS Rust platform binaries (release)..."
    (cd "${ROOT_DIR}" && cargo build --release \
        -p nox-init \
        -p nox-sh \
        -p nox-tools \
        -p nox-desktop \
        -p nox-vm)
else
    echo "[1/6] Using existing release Rust binaries in target/release/..."
fi

for bin in nox-init nox-sh noxctl nox-pkg nox-dash nox-install nox-panel nox-center nox-wallpaper nox-cosmic-session; do
    cp -f "${ROOT_DIR}/target/release/${bin}" "${STAGE_DIR}/bin/${bin}"
done
cp -f "${ROOT_DIR}/target/release/nox-vm" "${DIST_DIR}/nox-vm"

# Copy Windows nox-vm.exe into dist/ if already built
if [[ -f "${ROOT_DIR}/target/x86_64-pc-windows-gnu/release/nox-vm.exe" ]]; then
    cp -f "${ROOT_DIR}/target/x86_64-pc-windows-gnu/release/nox-vm.exe" "${DIST_DIR}/nox-vm.exe"
fi

rm -rf "${STAGE_DIR}/rootfs-overlay"
cp -a "${ROOT_DIR}/os-builder/rootfs-overlay" "${STAGE_DIR}/rootfs-overlay"
mkdir -p "${STAGE_DIR}/rootfs-overlay/usr/share/nox/icons"
if [[ -f "${ROOT_DIR}/assets/branding/nox-wallpaper.png" ]]; then
    cp -f "${ROOT_DIR}/assets/branding/nox-wallpaper.png" \
        "${STAGE_DIR}/rootfs-overlay/usr/share/nox/wallpaper.png"
else
    "${ROOT_DIR}/target/release/nox-wallpaper" --width 1920 --height 1080 \
        --output "${STAGE_DIR}/rootfs-overlay/usr/share/nox/wallpaper.png"
fi
cp -f "${ROOT_DIR}/assets/branding/nox-logo.svg" "${STAGE_DIR}/rootfs-overlay/usr/share/nox/icons/nox-start.svg"
cp -f "${ROOT_DIR}/assets/branding/nox-logo.png" "${STAGE_DIR}/rootfs-overlay/usr/share/nox/icons/nox-start.png"
cp -f "${ROOT_DIR}/assets/branding/icons/"*.svg "${STAGE_DIR}/rootfs-overlay/usr/share/nox/icons/"
cp -f "${ROOT_DIR}/os-builder/Dockerfile.rootfs" "${STAGE_DIR}/Dockerfile"

# Detect GCE Ubuntu mirror for blazing fast local apt downloads
MIRROR_ARG=""
if grep -q "gce.archive.ubuntu.com" /etc/apt/sources.list.d/ubuntu.sources 2>/dev/null; then
    MIRROR_ARG="--build-arg UBUNTU_MIRROR=http://us-central1.gce.archive.ubuntu.com/ubuntu/"
fi

echo "[2/6] Building Ubuntu 24.04 Server + Rust + Desktop rootfs in Docker..."
# shellcheck disable=SC2086
docker build --no-cache=false ${MIRROR_ARG} -t nox-os-rootfs:latest "${STAGE_DIR}"

echo "[3/6] Exporting rootfs filesystem tree..."
rm -rf "${ROOTFS_DIR}"
mkdir -p "${ROOTFS_DIR}"
CID="$(docker create nox-os-rootfs:latest /sbin/nox-init)"
trap 'docker rm -f "${CID}" >/dev/null 2>&1 || true' EXIT
docker export "${CID}" | tar -xf - -C "${ROOTFS_DIR}"
docker rm -f "${CID}" >/dev/null 2>&1 || true

# Write clean /etc/hostname, /etc/hosts, and remove Docker sentinel
rm -f "${ROOTFS_DIR}/.dockerenv"
echo "nox-os" > "${ROOTFS_DIR}/etc/hostname"
printf "127.0.0.1\tlocalhost\n127.0.1.1\tnox-os\n::1\tlocalhost ip6-localhost ip6-loopback\n" > "${ROOTFS_DIR}/etc/hosts"

# Extract kernel & initrd to dist/
KERNEL_FILE="$(ls "${ROOTFS_DIR}"/boot/vmlinuz-* | sort -V | tail -n 1)"
INITRD_FILE="$(ls "${ROOTFS_DIR}"/boot/initrd.img-* | sort -V | tail -n 1)"
cp -f "${KERNEL_FILE}" "${DIST_DIR}/vmlinuz-nox"
cp -f "${INITRD_FILE}" "${DIST_DIR}/initrd-nox.img"
chmod 0644 "${DIST_DIR}/vmlinuz-nox" "${DIST_DIR}/initrd-nox.img"

echo "[4/6] Creating bootable ext4 disk image (dist/nox-os.img)..."
ROOTFS_MB=$(du -sm "${ROOTFS_DIR}" | awk '{print $1}')
IMG_MB=$(( ROOTFS_MB + 384 ))
rm -f "${DIST_DIR}/nox-os.img"
truncate -s "${IMG_MB}M" "${DIST_DIR}/nox-os.img"
/sbin/mke2fs -t ext4 -d "${ROOTFS_DIR}" -L NOX_ROOT -q -F "${DIST_DIR}/nox-os.img"

echo "[5/6] Compressing SquashFS and building hybrid BIOS+UEFI ISO (dist/nox-os.iso)..."
rm -rf "${ISO_DIR}"
mkdir -p "${ISO_DIR}/live" "${ISO_DIR}/boot/grub"
mksquashfs "${ROOTFS_DIR}" "${ISO_DIR}/live/filesystem.squashfs" \
    -comp zstd -Xcompression-level 6 -noappend -quiet \
    -e boot/vmlinuz-* boot/initrd.img-*

cp -f "${DIST_DIR}/vmlinuz-nox" "${ISO_DIR}/live/vmlinuz"
cp -f "${DIST_DIR}/initrd-nox.img" "${ISO_DIR}/live/initrd.img"

cat > "${ISO_DIR}/boot/grub/grub.cfg" << 'EOF'
set default=0
set timeout=5

menuentry "Nox OS 0.1.0 (Umbra) — Live Desktop & Installer" {
    linux /live/vmlinuz boot=nox-live init=/sbin/nox-init console=tty0 console=ttyS0,115200 quiet
    initrd /live/initrd.img
}

menuentry "Nox OS 0.1.0 (Umbra) — Headless / Serial Console (nox-sh)" {
    linux /live/vmlinuz boot=nox-live init=/sbin/nox-init nox.headless=1 console=ttyS0,115200 console=tty0
    initrd /live/initrd.img
}
EOF

grub-mkrescue -o "${DIST_DIR}/nox-os.iso" "${ISO_DIR}" -- -volid NOX_OS >/dev/null 2>&1 || \
    grub-mkrescue -o "${DIST_DIR}/nox-os.iso" "${ISO_DIR}"

echo "[6/6] Build complete! Artifacts in ${DIST_DIR}:"
ls -lh "${DIST_DIR}/"
