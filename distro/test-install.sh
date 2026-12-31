#!/usr/bin/env bash
# End-to-end install test: boots a MUTHUR OS ISO in QEMU with a blank disk,
# runs muthur-install unattended, then boots the installed disk on its own and
# checks the result (real login, MUTHUR's light GUI after a password on the first
# screen of the terminal edition, muthur doctor, root on the disk, root locked,
# SSH and cloud-init off). It then runs a full Arch update with a kernel
# reinstall, which needs the network, and boots the disk once more.
#
# With UPDATE_TEST=<out of distro/make-test-repos.sh> it also updates MUTHUR
# itself from a signed test repository, checks that a changed package is
# refused, and takes the update back, on the running system and from the live
# one. The ISO must hold the muthur-keyring made there. Needs python3.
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
WORK="$(cd "$WORK" && pwd)"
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

export ISO DISK ACCEL FW_ARGS EXPECTED
export LIB="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/test-install.exp"
export NIC="${QEMU_NIC:-user,model=virtio-net-pci}"

# The repositories that the installed system updates MUTHUR from.
export UPDATES="${UPDATE_TEST:+$UPDATE_TEST/www}"
if [ -n "$UPDATES" ]; then
    [ -d "$UPDATES/good" ] || { echo "test-install: no test repositories in $UPDATE_TEST" >&2; exit 1; }
    ln -sfn tampered "$UPDATES/current"
    (cd "$UPDATES" && exec python3 -m http.server --bind 127.0.0.1 "${UPDATE_PORT:-8017}" >"$WORK/updates.log" 2>&1) &
    trap 'kill %1' EXIT
    export UPDATES_LOG="$WORK/updates.log"
    for _ in 1 2 3 4 5 6 7 8 9 10; do
        (: <"/dev/tcp/127.0.0.1/${UPDATE_PORT:-8017}") 2>/dev/null && break
        sleep 1
    done
    kill -0 %1 2>/dev/null || { cat "$UPDATES_LOG" >&2; echo "test-install: the update server did not start" >&2; exit 1; }
fi

rm -f "$DISK"
qemu-img create -q -f qcow2 "$DISK" 10G
echo ">> Stage 1: install from $ISO onto a blank disk (accel=$ACCEL, firmware=$FIRMWARE, edition=$EXPECTED)"

EDITION_ARGS="${EDITION:+--edition $EDITION}" \
    LOG="$WORK/install.log" expect <<'EXPECT'
set timeout 1800
log_file -noappend $env(LOG)
source $env(LIB)
computer -cdrom $env(ISO) -boot d
live_shell
if {$env(EDITION_ARGS) ne ""} {
    send "printf 'muthur-test-pw\\n' > /tmp/pw && muthur-install --disk /dev/vda --user tester --password-file /tmp/pw --keymap uk --timezone Europe/Bratislava --locale en_IE.UTF-8 --yes $env(EDITION_ARGS); echo INSTALL_EXIT=\$?\r"
} else {
    # Somebody at the keyboard, who also gets things wrong.
    proc answer {question reply} {
        expect {
            $question { send "$reply\r" }
            timeout { fail "the installer did not ask: $question" }
        }
    }
    # The disk held something, which has to be shown before it goes.
    send "mkfs.ext4 -qF -L HOLIDAYS /dev/vda; muthur-install; echo INSTALL_EXIT=\$?\r"
    set timeout 60
    if {$env(EXPECTED) ne "terminal"} { answer "Install which edition?" "" }
    answer "Keyboard layout" "uk"
    answer "Time zone" "bratis"
    expect "Europe/Bratislava" {} timeout { fail "the time zone was not found by a part of its name" }
    answer "Time zone" "europe/bratislava"
    answer "Language" "en_IE.UTF-8"
    answer "Name of this computer" ""
    answer "New user name:" "root"
    answer "New user name:" "tester"
    answer "Password for tester:" "muthur-test-pw"
    answer "Repeat password:" "something-else"
    answer "Password for tester:" "muthur-test-pw"
    answer "Repeat password:" "muthur-test-pw"
    answer "Install MUTHUR OS to which disk?" "7"
    answer "Install MUTHUR OS to which disk?" "1"
    expect "EVERYTHING ON /dev/vda WILL BE ERASED" {} timeout { fail "no warning before the disk is erased" }
    expect "HOLIDAYS" {} timeout { fail "the warning does not say what is on the disk" }
    answer "Type the disk name" "yes"
    expect -re {INSTALL_EXIT=[1-9]} {} timeout { fail "the installer went on without the right answer" }
    send "blkid -L HOLIDAYS >/dev/null; echo KEPT=\$?\r"
    expect {
        -re {KEPT=0} {}
        -re {KEPT=[1-9]} { fail "the disk was changed before the last question was answered" }
        timeout { fail "no answer about the disk" }
    }
    send "printf 'muthur-test-pw\\n' > /tmp/pw && muthur-install --user tester --password-file /tmp/pw --keymap uk --timezone Europe/Bratislava --locale en_IE.UTF-8 --hostname muthur --disk /dev/vda; echo INSTALL_EXIT=\$?\r"
    if {$env(EXPECTED) ne "terminal"} { answer "Install which edition?" "" }
    answer "Type the disk name" "/dev/vda"
    set timeout 1800
}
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
LOG="$WORK/firstboot.log" expect <<'EXPECT'
set timeout 900
log_file -noappend $env(LOG)
source $env(LIB)
computer -boot c
log_in
if {[run "muthur doctor" DOCTOR_EXIT] != 0} { fail "muthur doctor failed on the installed system" }
if {[run "findmnt -no SOURCE / | grep -q '^/dev/vda'" ROOT_ON_DISK] != 0} { fail "/ is not on the installed disk" }
if {[run "echo | su -c true root >/dev/null 2>&1; test \$? -ne 0" ROOT_LOCKED] != 0} { fail "root accepts an empty password" }
if {[run "test ! -e /etc/systemd/system/getty@tty1.service.d/autologin.conf" NO_AUTOLOGIN] != 0} { fail "live autologin left on the installed system" }
if {[run "id -nG | grep -qw wheel" IN_WHEEL] != 0} { fail "the new user is not in wheel" }
if {[run "test ! -e /usr/share/muthur/editions" NO_LEFTOVERS] != 0} { fail "the installer's own files were left on the disk" }
if {[run "sudo -S -p '' true <<< muthur-test-pw" SUDO] != 0} { fail "the new user cannot use sudo" }

# What was answered in the installer.
if {[run "grep -qx KEYMAP=uk /etc/vconsole.conf" KEYMAP] != 0} { fail "the keyboard layout was not set" }
if {[run "readlink /etc/localtime | grep -qx /usr/share/zoneinfo/Europe/Bratislava" ZONE] != 0} { fail "the time zone was not set" }
if {[run {test "$LANG" = en_IE.UTF-8 && locale -a | grep -qix en_IE.utf8} LANGUAGE] != 0} { fail "the language was not set" }
if {[run "id -nG | grep -qw input" INPUT_GROUP] == 0} { fail "the new user may read every keyboard (group input)" }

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
    # The compositor gets the keyboard and the mouse from the login service.
    set has_input {for p in $(pgrep -x cage); do sudo -S -p '' ls -l /proc/$p/fd <<< muthur-test-pw; done | grep -q /dev/input/event}
    if {[run $has_input COMPOSITOR_INPUT] != 0} { fail "the desktop has no keyboard and mouse" }
    if {[run "pacman -Q muthur-console-git >/dev/null 2>&1" TEXT_SCREEN] == 0} { fail "the text screen is still installed beside the desktop" }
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

# MUTHUR's own updates: a changed package is refused, a signed one arrives, it
# can be taken back, and arrives again. distro/test-updates.sh has every way a
# package can be wrong; this is the whole path on a real installation.
if {$env(UPDATES) ne ""} {
    proc serve {case} { global env; exec ln -sfn $case $env(UPDATES)/current }
    set new_version {pacman -Q muthur-cli-git | grep -q ' 99\.1-1$'}
    if {[run "test -f /usr/share/pacman/keyrings/muthur.gpg && tail -n1 /etc/pacman.conf | grep -q muthur-repo" SOURCE] != 0} { fail "the installed system has no update source" }
    if {[run "$sudo muthur-update --yes $secret" TAMPERED] == 0} { fail "a changed package was accepted" }
    # Refused for what it is, not because nobody could reach the server.
    if {[catch {exec grep -qE {GET /current/muthur-cli-git-99\.1-1-[^ ]*zst .* 200} $env(UPDATES_LOG)}]} { fail "the changed package was never fetched, so the refusal proves nothing" }
    if {[run $new_version REFUSED] == 0} { fail "the changed package was installed" }
    serve good
    if {[run "$sudo muthur-update --yes $secret" MUTHUR_UPDATE] != 0} { fail "MUTHUR could not be updated" }
    if {[run "$new_version && test -f /usr/share/muthur/update-test" ARRIVED] != 0} { fail "the update of MUTHUR did not arrive" }
    # The version from the ISO is not on the server any more: the installer kept
    # it, so there is a way back all the same.
    exec sh -c "rm -f $env(UPDATES)/good/muthur-cli-git-0*"
    if {[run "$sudo muthur-update --undo --yes $secret" UNDO] != 0} { fail "the update could not be taken back" }
    if {[run $new_version UNDONE] == 0} { fail "the update is still there after going back" }
    if {[run "$sudo muthur-update --yes $secret" UPDATE_AGAIN] != 0} { fail "MUTHUR could not be updated again" }
}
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

if [ -n "$UPDATES" ]; then
    echo ">> Stage 3: take the update back from the live system, as if the disk did not start"
    LOG="$WORK/rescue.log" expect <<'EXPECT'
set timeout 900
log_file -noappend $env(LOG)
source $env(LIB)
# UEFI remembers the installed system and would start that; bootindex is what
# choosing the medium in the boot menu does.
computer -drive file=$env(ISO),if=none,id=live,media=cdrom,readonly=on -device ide-cd,drive=live,bootindex=0
live_shell
# Word for word what docs/UPDATES.md says.
if {[run "mount LABEL=MUTHUR /mnt" RESCUE_MOUNT] != 0} { fail "the installed system could not be mounted" }
if {$env(FW_ARGS) ne ""} {
    if {[run "mount LABEL=MUTHUR_ESP /mnt/boot" RESCUE_BOOT] != 0} { fail "the boot partition could not be mounted" }
}
if {[run "arch-chroot /mnt muthur-update --undo --yes" RESCUE_UNDO] != 0} { fail "the update could not be taken back from the live system" }
if {[run "umount -R /mnt" RESCUE_UNMOUNT] != 0} { fail "the disk stayed busy" }
send "poweroff\r"
expect { eof {} timeout { fail "did not power off" } }
EXPECT
fi

echo ">> Last stage: boot again after the update"
LOG="$WORK/after-update.log" expect <<'EXPECT'
set timeout 900
log_file -noappend $env(LOG)
source $env(LIB)
computer -boot c
log_in
if {[run "muthur doctor" DOCTOR_EXIT] != 0} { fail "muthur doctor failed after the update" }
if {[run {systemctl is-enabled -q sshd.service || systemctl list-units --state=active --no-legend 'sshd*' | grep .} SSH_ON] == 0} { fail "the update switched SSH on" }
if {$env(UPDATES) ne "" && [run "test -e /usr/share/muthur/update-test" RESCUED] == 0} { fail "the update is still there after going back from the live system" }
if {$env(EXPECTED) eq "terminal"} { check_first_screen }
send_user "\nINSTALL TEST PASSED ($env(EXPECTED) edition)\n"
EXPECT
