#!/usr/bin/env bash
# End-to-end install test: boots a MUTHUR OS ISO in QEMU with a blank disk,
# runs muthur-install unattended, then boots the installed disk on its own and
# checks the result (real login, MUTHUR's light GUI after a password on the first
# screen of the terminal edition, muthur doctor, root on the disk, root locked,
# SSH and cloud-init off). It then runs a full Arch update with a kernel
# reinstall, which needs the network, and boots the disk once more.
#
#   distro/test-install.sh <muthur-os.iso> [workdir]
#   FIRMWARE=uefi distro/test-install.sh <muthur-os.iso> [workdir]
#   EDITION=kiosk distro/test-install.sh <muthur-os-session.iso> [workdir]
#
# EDITION is passed to muthur-install (terminal, desktop or kiosk). Without it
# the installer's own default is tested: the edition of the image. The kiosk
# image has no root shell to type into, so test kiosk from the session image.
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

case "$(basename "$ISO")" in
    *kiosk*) echo "test-install: the kiosk image has no serial root shell; use the session image with EDITION=kiosk" >&2; exit 1 ;;
    *session*) IMAGE_EDITION="desktop" ;;
    *) IMAGE_EDITION="terminal" ;;
esac
EXPECTED="${EDITION:-$IMAGE_EDITION}"

rm -f "$DISK"
qemu-img create -q -f qcow2 "$DISK" 10G
echo ">> Stage 1: install from $ISO onto a blank disk (accel=$ACCEL, firmware=$FIRMWARE, edition=$EXPECTED)"

ISO="$ISO" DISK="$DISK" ACCEL="$ACCEL" FW_ARGS="$FW_ARGS" EDITION_ARGS="${EDITION:+--edition $EDITION}" \
    LOG="$WORK/install.log" expect <<'EXPECT'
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
send "printf 'muthur-test-pw\\n' > /tmp/pw && muthur-install --disk /dev/vda --user tester --password-file /tmp/pw --yes $env(EDITION_ARGS); echo INSTALL_EXIT=\$?\r"
expect {
    -re {INSTALL_EXIT=0} {}
    -re {INSTALL_EXIT=[1-9]} { fail "muthur-install failed (see install.log)" }
    timeout { fail "installer did not finish" }
}
# The installer must leave nothing mounted under its target.
send "findmnt -R /mnt/muthur-target >/dev/null; echo MOUNTCHECK=\$?\r"
expect {
    -re {MOUNTCHECK=1} {}
    -re {MOUNTCHECK=0} { fail "muthur-install left mounts under /mnt/muthur-target" }
    timeout { fail "mount check did not answer" }
}
send "poweroff\r"
expect eof
EXPECT

echo ">> Stage 2: boot the installed disk without the ISO"
DISK="$DISK" ACCEL="$ACCEL" FW_ARGS="$FW_ARGS" EXPECTED="$EXPECTED" LOG="$WORK/firstboot.log" expect <<'EXPECT'
set timeout 900
log_file -noappend $env(LOG)
proc fail {msg} { send_user "\nTEST FAILED: $msg\n"; exit 1 }
spawn qemu-system-x86_64 -machine accel=$env(ACCEL) -m 3072 -smp 2 -nographic {*}$env(FW_ARGS) \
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
# Types on the first screen through QEMU's monitor (Ctrl-A C switches to it).
proc type_on_screen {text} {
    send "\001c"
    expect "(qemu)"
    foreach char [split $text ""] {
        set key [string map [list - minus \n ret] $char]
        send "sendkey $key\r"
        expect "(qemu)"
        sleep 0.3
    }
    send "\001c\r"
    expect -re {\$ }
}
# The password is asked first, on the console that MUTHUR's light GUI then
# draws on; only then does the GUI open, as that user.
proc check_first_screen {} {
    if {[run "for i in \$(seq 90); do pgrep -t tty1 -x agetty >/dev/null && break; sleep 1; done; pgrep -t tty1 -x agetty >/dev/null && test -e /run/muthur-gui" SCREEN_LOGIN] != 0} { fail "no login for the GUI on the first screen" }
    if {[run "pgrep -x muthur-kms >/dev/null || pgrep -f 'muthur shell\$' >/dev/null" EARLY] == 0} { fail "the interface started before anyone logged in" }
    type_on_screen "tester\n"
    sleep 5
    type_on_screen "muthur-test-pw\n"
    if {[run "for i in \$(seq 90); do pgrep -u tester -x muthur-kms >/dev/null && break; sleep 1; done; pgrep -u tester -x muthur-kms >/dev/null" INTERFACE] != 0} {
        fail "the GUI did not open after logging in on the first screen"
    }
    # It draws as that user: it holds the graphics card and did not fall back
    # to the text interface.
    set holds_card {for p in $(pgrep -u tester -x muthur-kms); do ls -l /proc/$p/fd; done 2>/dev/null | grep -q /dev/dri/card}
    if {[run "for i in \$(seq 30); do $holds_card && break; sleep 1; done; $holds_card" DRAWS] != 0} { fail "the GUI of the user does not draw on the graphics card" }
    if {[run "pgrep -f 'muthur shell\$' >/dev/null || pgrep -x kmscon >/dev/null" TEXT_BESIDE] == 0} { fail "the text interface or kmscon runs beside the GUI" }
    # A session on the seat: the user can power off without a password.
    if {[run "loginctl list-sessions --no-legend | grep -E ' tester +seat0 ' >/dev/null" SEAT] != 0} { fail "the session on the first screen has no seat" }
}
if {[run "muthur doctor" DOCTOR_EXIT] != 0} { fail "muthur doctor failed on the installed system" }
if {[run "findmnt -no SOURCE / | grep -q '^/dev/vda'" ROOT_ON_DISK] != 0} { fail "/ is not on the installed disk" }
if {[run "echo | su -c true root >/dev/null 2>&1; test \$? -ne 0" ROOT_LOCKED] != 0} { fail "root accepts an empty password" }
if {[run "test ! -e /etc/systemd/system/getty@tty1.service.d/autologin.conf" NO_AUTOLOGIN] != 0} { fail "live autologin left on the installed system" }
if {[run "id -nG | grep -qw wheel" IN_WHEEL] != 0} { fail "the new user is not in wheel" }
if {[run "test ! -e /usr/share/muthur/editions" NO_LEFTOVERS] != 0} { fail "the installer's own files were left on the disk" }
if {[run "sudo -S -p '' true <<< muthur-test-pw" SUDO] != 0} { fail "the new user cannot use sudo" }

# The edition: what is on the disk, what runs, and what is locked.
if {$env(EXPECTED) eq "terminal"} {
    foreach package {muthur-os-terminal-git webkit2gtk-4.1 gtk3 mesa cage greetd} {
        if {[run "pacman -Q $package >/dev/null 2>&1" GONE] == 0} { fail "$package is still installed on the terminal edition" }
    }
    if {[run "systemctl cat display-manager.service >/dev/null 2>&1" NO_GRAPHICAL] == 0} { fail "the terminal edition starts a graphical session" }
    if {[run "pacman -Q nodejs >/dev/null 2>&1" NODE] == 0} { fail "Node.js is on the terminal edition" }
    if {[run "test -e /etc/muthur/live-autologin" LIVE_LOGIN] == 0} { fail "the live autologin was copied to the disk" }
    check_first_screen
} else {
    if {[run "for i in \$(seq 90); do pgrep -u tester muthur-os-termi >/dev/null && break; sleep 5; done; pgrep -u tester muthur-os-termi >/dev/null" APP] != 0} {
        fail "MUTHUR did not start as the new user"
    }
}
set locked [expr {$env(EXPECTED) eq "kiosk"}]
if {([run "busctl get-property org.freedesktop.login1 /org/freedesktop/login1 org.freedesktop.login1.Manager HandlePowerKey | grep -q ignore" POWER_KEY] == 0) != $locked} {
    fail "the power key is not what the $env(EXPECTED) edition promises"
}
if {([run "grep -qx 0 /proc/sys/kernel/sysrq" SYSRQ] == 0) != $locked} { fail "SysRq is not what the $env(EXPECTED) edition promises" }
if {[run "systemctl --failed --no-legend | tee /dev/stderr | grep -q ." FAILED_UNITS] == 0} { fail "a service failed to start" }
# A service that fails and starts again for ever is not listed as failed. Once
# is normal: the journal restarts when the boot moves to the real disk.
if {[run "systemctl show '*.service' -p Id,NRestarts | grep -E -C1 'NRestarts=(\[3-9]|\[1-9]\[0-9])'" RESTARTING] == 0} { fail "a service keeps restarting" }

# Nothing listens for remote logins, and there is no cloud set-up.
if {[run {systemctl is-enabled -q sshd.service || systemctl is-enabled -q sshd.socket} SSH_ENABLED] == 0} { fail "SSH is enabled on the installed system" }
if {[run {systemctl list-units --state=active --no-legend 'sshd*' | grep .} SSH_ACTIVE] == 0} { fail "an SSH service or socket is running" }
if {[run {ss -Hltn 'sport = :22' | grep .} PORT_22] == 0} { fail "something listens on port 22" }
if {[run {pacman -Q cloud-init >/dev/null 2>&1} CLOUD_INIT] == 0} { fail "cloud-init is installed" }
if {[run {pacman -Q linux-firmware iwd >/dev/null && systemctl is-active -q iwd} WIFI] != 0} { fail "firmware or Wi-Fi is missing on the installed system" }

# Arch's signing keys are there, a full update works, a signed package installs,
# and a kernel install (which rebuilds the initramfs) leaves a system that boots.
set sudo {sudo -S -p ''}
set secret {<<< muthur-test-pw}
if {[run "$sudo pacman-key --list-keys $secret 2>/dev/null | grep -q archlinux.org" KEYS] != 0} { fail "no Arch package signing keys" }
set timeout 1800
if {[run "$sudo pacman -Syu --noconfirm --needed tree $secret" UPDATE] != 0} { fail "the full Arch update failed" }
if {[run "tree --version >/dev/null" SIGNED_PACKAGE] != 0} { fail "the package did not install" }
if {[run "$sudo pacman -S --noconfirm linux $secret" KERNEL] != 0} { fail "reinstalling the kernel failed" }
# CPU fixes are loaded from the start of the initramfs. The installed one holds
# only those for the CPU it was built on, and there are none for some virtual
# CPUs, so build one without that narrowing and look for both makers' files.
if {[run "$sudo sh -c 'mkinitcpio -S autodetect -k /boot/vmlinuz-linux -g /tmp/all.img >/dev/null 2>&1; lsinitcpio --early /tmp/all.img > /tmp/early; grep -q GenuineIntel.bin /tmp/early && grep -q AuthenticAMD.bin /tmp/early' $secret" MICROCODE] != 0} {
    run "$sudo cat /tmp/early $secret; grep -m1 vendor_id /proc/cpuinfo" EARLY
    fail "the initramfs does not take in the CPU microcode"
}
set timeout 900
send "$sudo poweroff $secret\r"
expect { eof {} timeout { fail "did not power off" } }
send_user "\nUPDATE PASSED\n"
EXPECT

echo ">> Stage 3: boot again after the update"
DISK="$DISK" ACCEL="$ACCEL" FW_ARGS="$FW_ARGS" EXPECTED="$EXPECTED" LOG="$WORK/after-update.log" expect <<'EXPECT'
set timeout 900
log_file -noappend $env(LOG)
proc fail {msg} { send_user "\nTEST FAILED: $msg\n"; exit 1 }
spawn qemu-system-x86_64 -machine accel=$env(ACCEL) -m 3072 -smp 2 -nographic {*}$env(FW_ARGS) \
    -drive file=$env(DISK),if=virtio,format=qcow2 -boot c -no-reboot
expect {
    "muthur login:" {}
    timeout { fail "the updated system did not reach a login prompt" }
    eof { fail "QEMU exited before login" }
}
send "tester\r"
expect "Password:" { send "muthur-test-pw\r" }
expect {
    -re {tester@muthur[^$]*\$ } {}
    timeout { fail "no shell after the update" }
}
proc run {cmd marker} {
    send "$cmd; echo $marker=\$?\r"
    expect {
        -re "$marker=(\\d+)" { return $expect_out(1,string) }
        timeout { fail "no result from: $cmd" }
    }
}
# Types on the first screen through QEMU's monitor (Ctrl-A C switches to it).
proc type_on_screen {text} {
    send "\001c"
    expect "(qemu)"
    foreach char [split $text ""] {
        set key [string map [list - minus \n ret] $char]
        send "sendkey $key\r"
        expect "(qemu)"
        sleep 0.3
    }
    send "\001c\r"
    expect -re {\$ }
}
# The password is asked first, on the console that MUTHUR's light GUI then
# draws on; only then does the GUI open, as that user.
proc check_first_screen {} {
    if {[run "for i in \$(seq 90); do pgrep -t tty1 -x agetty >/dev/null && break; sleep 1; done; pgrep -t tty1 -x agetty >/dev/null && test -e /run/muthur-gui" SCREEN_LOGIN] != 0} { fail "no login for the GUI on the first screen" }
    if {[run "pgrep -x muthur-kms >/dev/null || pgrep -f 'muthur shell\$' >/dev/null" EARLY] == 0} { fail "the interface started before anyone logged in" }
    type_on_screen "tester\n"
    sleep 5
    type_on_screen "muthur-test-pw\n"
    if {[run "for i in \$(seq 90); do pgrep -u tester -x muthur-kms >/dev/null && break; sleep 1; done; pgrep -u tester -x muthur-kms >/dev/null" INTERFACE] != 0} {
        fail "the GUI did not open after logging in on the first screen"
    }
    # It draws as that user: it holds the graphics card and did not fall back
    # to the text interface.
    set holds_card {for p in $(pgrep -u tester -x muthur-kms); do ls -l /proc/$p/fd; done 2>/dev/null | grep -q /dev/dri/card}
    if {[run "for i in \$(seq 30); do $holds_card && break; sleep 1; done; $holds_card" DRAWS] != 0} { fail "the GUI of the user does not draw on the graphics card" }
    if {[run "pgrep -f 'muthur shell\$' >/dev/null || pgrep -x kmscon >/dev/null" TEXT_BESIDE] == 0} { fail "the text interface or kmscon runs beside the GUI" }
    # A session on the seat: the user can power off without a password.
    if {[run "loginctl list-sessions --no-legend | grep -E ' tester +seat0 ' >/dev/null" SEAT] != 0} { fail "the session on the first screen has no seat" }
}
if {[run "muthur doctor" DOCTOR_EXIT] != 0} { fail "muthur doctor failed after the update" }
if {[run {systemctl is-enabled -q sshd.service || systemctl list-units --state=active --no-legend 'sshd*' | grep .} SSH_ON] == 0} { fail "the update switched SSH on" }
if {$env(EXPECTED) eq "terminal"} { check_first_screen }
send_user "\nINSTALL TEST PASSED ($env(EXPECTED) edition)\n"
EXPECT
