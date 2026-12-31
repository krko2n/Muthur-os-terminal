#!/usr/bin/env bash
# Boots a MUTHUR OS ISO in QEMU with a virtual screen and saves what the
# screen shows after a delay. For the session preset this is MUTHUR running
# fullscreen in cage; for bare-core it is the text interface in kmscon.
#
#   distro/screenshot-iso.sh <iso> <out.ppm> [seconds-to-wait]
#
# Needs qemu-system-x86_64 and expect. Software emulation is slow: allow a few
# minutes for the desktop to appear (default wait: 360 s without KVM).
set -euo pipefail

ISO="${1:?usage: distro/screenshot-iso.sh <iso> <out.ppm> [seconds]}"
OUT="${2:?usage: distro/screenshot-iso.sh <iso> <out.ppm> [seconds]}"
ACCEL="tcg"
[ -w /dev/kvm ] && ACCEL="kvm"
WAIT="${3:-$([ "$ACCEL" = kvm ] && echo 60 || echo 360)}"
[ -f "$ISO" ] || { echo "screenshot-iso: no such file: $ISO" >&2; exit 1; }
OUT="$(cd "$(dirname "$OUT")" && pwd)/$(basename "$OUT")"

echo ">> Booting $ISO (accel=$ACCEL), screenshot after ${WAIT}s -> $OUT"
ISO="$ISO" OUT="$OUT" WAIT="$WAIT" ACCEL="$ACCEL" expect <<'EXPECT'
set timeout [expr {$env(WAIT) + 120}]
spawn qemu-system-x86_64 -machine accel=$env(ACCEL) -m 3072 -smp 2 \
    -vga std -display none -serial null -monitor stdio \
    -cdrom $env(ISO) -boot d -no-reboot -nic user,model=virtio-net-pci
expect "(qemu)"
sleep $env(WAIT)
send "screendump $env(OUT)\r"
expect "(qemu)"
send "quit\r"
expect eof
EXPECT
[ -s "$OUT" ] || { echo "screenshot-iso: no screenshot written" >&2; exit 1; }
echo ">> Saved $OUT"
