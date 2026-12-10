#!/usr/bin/env bash
# End-to-end install test: boots a MUTHUR OS ISO in QEMU with a blank disk,
# runs muthur-install unattended, then boots the installed disk on its own and
# checks the result (real login, muthur doctor, root on the disk, root locked).
#
#   distro/test-install.sh <muthur-os.iso> [workdir]
#
# Needs qemu-system-x86_64, qemu-img and expect. BIOS firmware (SeaBIOS) is
# used, so the syslinux path is what gets tested.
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

rm -f "$DISK"
qemu-img create -q -f qcow2 "$DISK" 10G
echo ">> Stage 1: install from $ISO onto a blank disk (accel=$ACCEL)"

ISO="$ISO" DISK="$DISK" ACCEL="$ACCEL" LOG="$WORK/install.log" expect <<'EXPECT'
set timeout 1800
log_file -noappend $env(LOG)
proc fail {msg} { send_user "\nTEST FAILED: $msg\n"; exit 1 }
spawn qemu-system-x86_64 -machine accel=$env(ACCEL) -m 3072 -smp 2 -nographic \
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
send "poweroff\r"
expect eof
EXPECT

echo ">> Stage 2: boot the installed disk without the ISO"
DISK="$DISK" ACCEL="$ACCEL" LOG="$WORK/firstboot.log" expect <<'EXPECT'
set timeout 900
log_file -noappend $env(LOG)
proc fail {msg} { send_user "\nTEST FAILED: $msg\n"; exit 1 }
spawn qemu-system-x86_64 -machine accel=$env(ACCEL) -m 2048 -smp 2 -nographic \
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
