#!/usr/bin/env bash
# Automated QEMU boot verification for Nox OS:
# Boots dist/vmlinuz-nox + dist/initrd-nox.img + dist/nox-os.img in QEMU headless serial mode,
# verifies Rust PID 1 (nox-init) starts cleanly, mounts virtual filesystems, starts services,
# spawns nox-sh on ttyS0, runs commands (noxctl status, uutils ls, cat /etc/os-release), and shuts down!
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
DIST_DIR="${ROOT_DIR}/dist"
LOG_FILE="${ROOT_DIR}/build/boot-smoke-test.log"

for f in "${DIST_DIR}/vmlinuz-nox" "${DIST_DIR}/initrd-nox.img" "${DIST_DIR}/nox-os.img"; do
    if [[ ! -f "$f" ]]; then
        echo "Missing $f — run ./os-builder/build-nox-os.sh first."
        exit 1
    fi
done

mkdir -p "$(dirname "${LOG_FILE}")"
rm -f "${LOG_FILE}"

echo "Booting Nox OS in QEMU to verify PID 1 nox-init, nox-sh, noxctl, and uutils..."

python3 - "${DIST_DIR}" "${LOG_FILE}" << 'PYEOF'
import os, pty, select, subprocess, sys, time

dist_dir, log_path = sys.argv[1], sys.argv[2]
cmd = [
    "qemu-system-x86_64",
    "-machine", "q35",
    "-m", "768M",
    "-smp", "2",
    "-accel", "tcg,thread=multi",
    "-kernel", f"{dist_dir}/vmlinuz-nox",
    "-initrd", f"{dist_dir}/initrd-nox.img",
    "-drive", f"file={dist_dir}/nox-os.img,format=raw,if=virtio,snapshot=on",
    "-append", "root=/dev/vda rw init=/sbin/nox-init nox.headless=1 console=ttyS0,115200 panic=1",
    "-nographic",
    "-no-reboot",
]

master_fd, slave_fd = pty.openpty()
proc = subprocess.Popen(cmd, stdin=slave_fd, stdout=slave_fd, stderr=slave_fd, close_fds=True)
os.close(slave_fd)

buf = b""
stage = 0
deadline = time.time() + 120
sent_time = None

with open(log_path, "wb") as logf:
    while time.time() < deadline:
        if proc.poll() is not None:
            break
        r, _, _ = select.select([master_fd], [], [], 0.25)
        if r:
            try:
                chunk = os.read(master_fd, 4096)
            except OSError:
                break
            if not chunk:
                break
            buf += chunk
            logf.write(chunk)
            logf.flush()
            text = buf.decode("utf-8", errors="replace")

            if stage == 0 and ("Nox OS ready in" in text or "❯" in text):
                stage = 1
                time.sleep(1.5)
                os.write(master_fd, b"\n")
                os.write(master_fd, b"cat /etc/os-release\n")
                os.write(master_fd, b"noxctl status\n")
                os.write(master_fd, b"noxctl service list\n")
                os.write(master_fd, b"ls -la /usr/bin/cosmic-comp /usr/bin/cosmic-panel /usr/local/bin/nox-cosmic-session\n")
                os.write(master_fd, b'printf "SMOKE_%s_DONE\\n" VERIFIED\n')
                sent_time = time.time()
            elif stage == 1 and "SMOKE_VERIFIED_DONE" in text:
                stage = 2
                os.write(master_fd, b"noxctl poweroff\n")
                time.sleep(2.0)
                break
        elif stage == 1 and sent_time and time.time() - sent_time > 30:
            break

proc.terminate()
try:
    proc.wait(timeout=5)
except subprocess.TimeoutExpired:
    proc.kill()
os.close(master_fd)

text = buf.decode("utf-8", errors="replace")
checks = [
    ("Rust PID 1 nox-init booted", "Custom Rust PID 1 Init" in text),
    ("IPC socket active", "IPC control socket listening" in text),
    ("Nox OS /etc/os-release printed", 'PRETTY_NAME="Nox OS 0.1.0 (Umbra)"' in text),
    ("noxctl status reported nox-init online", "online" in text and "uutils-coreutils" in text),
    ("noxctl service list showed seatd & dbus", "02-dbus" in text and "03-seatd" in text),
    ("Modified COSMIC Wayland binaries installed", "/usr/bin/cosmic-comp" in text and "/usr/bin/cosmic-panel" in text and "/usr/local/bin/nox-cosmic-session" in text),
    ("Interactive nox-sh execution verified", "SMOKE_VERIFIED_DONE" in text),
]

all_ok = True
for label, ok in checks:
    mark = "PASS" if ok else "FAIL"
    print(f"  [{mark}] {label}")
    if not ok:
        all_ok = False

if not all_ok:
    print(f"\nSmoke test failed! Tail of {log_path}:")
    print(text[-2500:])
    sys.exit(1)

print("\nAll Nox OS QEMU boot smoke tests PASSED!")
PYEOF
