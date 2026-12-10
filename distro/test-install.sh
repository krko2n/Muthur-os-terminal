#!/usr/bin/env bash
# End-to-end install test: boots a MUTHUR OS ISO in QEMU with a blank disk,
# runs muthur-install unattended, then boots the installed disk on its own and
# checks the result (real login, muthur doctor, root on the disk, root locked).
#
#   distro/test-install.sh <muthur-os.iso> [workdir]
#   FIRMWARE=uefi distro/test-install.sh <muthur-os.iso> [workdir]
#
# Needs qemu-system-x86_64, qemu-img and expect. FIRMWARE=bios (default) boots
# SeaBIOS and tests the MBR + syslinux path; FIRMWARE=uefi boots OVMF (package
# edk2-ovmf) and tests the GPT + systemd-boot path.
set -euo pipefail

ISO="${1:?usage: distro/test-install.sh <iso> [workdir]}"
WORK="${2:-$(mktemp -d)}"
mkdir -p "$WORK"
DISK="$WORK/muthur-disk.qcow2"
for tool in qemu-system-x86_64 qemu-img expect; do
    command -v "$tool" >/dev/null || { echo "test-install: $tool not installed" >&2; exit 1; }
done
ACCEL="tcg"
[ -w /dev/kvm ] && ACCEL="kvm"
FIRMWARE="${FIRMWARE:-bios}"
FW_ARGS=""
if [ "$FIRMWARE" = "uefi" ]; then
    OVMF_CODE="${OVMF_CODE:-/usr/share/edk2/x64/OVMF_CODE.4m.fd}"
    OVMF_VARS_SRC="${OVMF_VARS:-/usr/share/edk2/x64/OVMF_VARS.4m.fd}"
    [ -f "$OVMF_CODE" ] || { echo "test-install: OVMF firmware not found (install edk2-ovmf)" >&2; exit 1; }
    cp "$OVMF_VARS_SRC" "$WORK/ovmf-vars.fd"
    FW_ARGS="-drive if=pflash,format=raw,readonly=on,file=$OVMF_CODE -drive if=pflash,format=raw,file=$WORK/ovmf-vars.fd"
elif [ "$FIRMWARE" != "bios" ]; then
    echo "test-install: FIRMWARE must be bios or uefi" >&2; exit 1
fi

rm -f "$DISK"
qemu-img create -q -f qcow2 "$DISK" 10G
echo ">> Stage 1: install from $ISO onto a blank disk (accel=$ACCEL, firmware=$FIRMWARE)"

ISO="$ISO" DISK="$DISK" ACCEL="$ACCEL" FW_ARGS="$FW_ARGS" LOG="$WORK/install.log" expect <<'EXPECT'
set timeout 1800
log_file -noappend $env(LOG)
proc fail {msg} { send_user "\nTEST FAILED: $msg\n"; exit 1 }
spawn qemu-system-x86_64 -machine accel=$env(ACCEL) -m 3072 -smp 2 -nographic {*}$env(FW_ARGS) \
    -cdrom $env(ISO) -drive file=$env(DISK),if=virtio,format=qcow2 -boot d -no-reboot
expect {
    -re {root@muthur[^#]*# } {}
    timeout { fail "live system did not reach a root shell" }
    eof { fail "QEMU exited early" }
}
send "printf 'muthur-test-pw\\n' > /tmp/pw && muthur-install --disk /dev/vda --user tester --password-file /tmp/pw --yes; echo INSTALL_EXIT=\$?\r"
expect {
    -re {INSTALL_EXIT=0} {}
    -re {INSTALL_EXIT=[1-9]} { fail "muthur-install failed (see install.log)" }
    timeout { fail "installer did not finish" }
}
# The installer must leave nothing mounted under its target.
send "findmnt -R /mnt/muthur-target >/dev/null && echo TARGET_STILL_MOUNTED || echo TARGET_UNMOUNTED\r"
expect {
    -re {\r\nTARGET_UNMOUNTED} {}
    -re {\r\nTARGET_STILL_MOUNTED} { fail "muthur-install left mounts under /mnt/muthur-target" }
    timeout { fail "mount check did not answer" }
}
send "poweroff\r"
expect eof
EXPECT

echo ">> Stage 2: boot the installed disk without the ISO"
DISK="$DISK" ACCEL="$ACCEL" FW_ARGS="$FW_ARGS" LOG="$WORK/firstboot.log" expect <<'EXPECT'
set timeout 900
log_file -noappend $env(LOG)
proc fail {msg} { send_user "\nTEST FAILED: $msg\n"; exit 1 }
spawn qemu-system-x86_64 -machine accel=$env(ACCEL) -m 2048 -smp 2 -nographic {*}$env(FW_ARGS) \
    -drive file=$env(DISK),if=virtio,format=qcow2 -boot c -no-reboot
expect {
    -re {root@muthur[^#]*# } { fail "installed system logged in as root by itself" }
    "muthur login:" {}
    timeout { fail "installed system did not reach a login prompt" }
    eof { fail "QEMU exited before login" }
}
send "tester\r"
expect "Password:" { send "muthur-test-pw\r" }
expect {
    -re {tester@muthur[^$]*\$ } {}
    "Login incorrect" { fail "the new user could not log in" }
    timeout { fail "no shell after login" }
}
proc run {cmd marker} {
    send "$cmd; echo $marker=\$?\r"
    expect {
        -re "$marker=(\\d+)" { return $expect_out(1,string) }
        timeout { fail "no result from: $cmd" }
    }
}
if {[run "muthur doctor" DOCTOR_EXIT] != 0} { fail "muthur doctor failed on the installed system" }
if {[run "findmnt -no SOURCE / | grep -q '^/dev/vda'" ROOT_ON_DISK] != 0} { fail "/ is not on the installed disk" }
if {[run "echo | su -c true root >/dev/null 2>&1; test \$? -ne 0" ROOT_LOCKED] != 0} { fail "root accepts an empty password" }
if {[run "test ! -e /etc/systemd/system/getty@tty1.service.d/autologin.conf" NO_AUTOLOGIN] != 0} { fail "live autologin left on the installed system" }
if {[run "id -nG | grep -qw wheel" IN_WHEEL] != 0} { fail "the new user is not in wheel" }
send_user "\nINSTALL TEST PASSED\n"
EXPECT
