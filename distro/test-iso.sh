#!/usr/bin/env bash
# Boots a MUTHUR OS ISO in QEMU on a serial console and checks the terminal-only
# promise: it logs in, shows the MUTHUR banner, 'muthur doctor' passes, the
# offline manual answers, and no GUI toolkit is installed. It also checks that
# SSH and cloud-init are off, firmware is there, and joins a Wi-Fi network with
# iwctl on two simulated radios (which says nothing about real Wi-Fi hardware).
# For a kiosk image it checks the opposite: the serial console must refuse a
# root login.
#
#   distro/test-iso.sh <muthur-os.iso> [transcript.log]
#
# Needs qemu-system-x86_64 and expect. Uses KVM when /dev/kvm exists,
# otherwise software emulation (slow: allow several minutes).
set -euo pipefail

ISO="${1:?usage: distro/test-iso.sh <iso> [transcript.log]}"
LOG="${2:-${ISO%.iso}-boot.log}"
[ -f "$ISO" ] || { echo "test-iso: no such file: $ISO" >&2; exit 1; }
command -v qemu-system-x86_64 >/dev/null || { echo "test-iso: qemu-system-x86_64 not installed" >&2; exit 1; }
command -v expect >/dev/null || { echo "test-iso: expect not installed" >&2; exit 1; }

ACCEL="tcg"
[ -w /dev/kvm ] && ACCEL="kvm"
echo ">> Booting $ISO (accel=$ACCEL), transcript: $LOG"

case "$(basename "$ISO")" in
    *kiosk*)
        # Kiosk: the serial console must not give anyone a root shell.
        ISO="$ISO" ACCEL="$ACCEL" LOG="$LOG" expect <<'EXPECT'
set timeout 1200
log_file -noappend $env(LOG)
proc fail {msg} { send_user "\nTEST FAILED: $msg\n"; exit 1 }
spawn qemu-system-x86_64 -machine accel=$env(ACCEL) -m 3072 -smp 2 -nographic \
    -cdrom $env(ISO) -boot d -no-reboot -nic user,model=virtio-net-pci
expect {
    -re {root@muthur[^#]*# } { fail "kiosk gave a root shell without login" }
    "login:" {}
    timeout { fail "no serial login prompt" }
    eof { fail "QEMU exited before the login prompt" }
}
send "root\r"
set timeout 60
expect {
    -re {root@muthur[^#]*# } { fail "root logged in without a password" }
    "Password:" {}
    "Login incorrect" {}
    timeout { fail "no response to the root login attempt" }
}
send "\r"
expect {
    -re {root@muthur[^#]*# } { fail "root logged in with an empty password" }
    "Login incorrect" {}
    timeout { fail "no response to the empty password" }
}
send_user "\nKIOSK LOCKDOWN TEST PASSED\n"
EXPECT
        exit 0 ;;
esac

ISO="$ISO" ACCEL="$ACCEL" LOG="$LOG" expect <<'EXPECT'
set timeout 1200
log_file -noappend $env(LOG)
proc fail {msg} { send_user "\nTEST FAILED: $msg\n"; exit 1 }

spawn qemu-system-x86_64 -machine accel=$env(ACCEL) -m 2048 -smp 2 -nographic \
    -cdrom $env(ISO) -boot d -no-reboot -nic user,model=virtio-net-pci

expect {
    "M U T H U R   O S" {}
    timeout { fail "no MUTHUR login banner" }
    eof { fail "QEMU exited before login" }
}
expect {
    -re {root@muthur[^#]*# } {}
    timeout { fail "no root shell prompt" }
}

proc run {cmd marker} {
    send "$cmd; echo $marker=\$?\r"
    expect {
        -re "$marker=(\\d+)" { return $expect_out(1,string) }
        timeout { fail "no result from: $cmd" }
    }
}

set rc [run "muthur doctor" DOCTOR_EXIT]
if {$rc != 0} { fail "muthur doctor exited $rc" }

send "muthur wiki search shortcuts | head -3\r"
expect {
    "Keyboard shortcuts" {}
    timeout { fail "offline manual did not answer" }
}

set rc [run "command -v muthur-os-terminal >/dev/null" GUI_PRESENT]
if {$rc == 0} { fail "the desktop app is installed on the terminal-only image" }

set rc [run "pacman -Q webkit2gtk-4.1 >/dev/null 2>&1" WEBKIT_PRESENT]
if {$rc == 0} { fail "WebKit is installed on the terminal-only image" }

set rc [run "muthur bogus-command >/dev/null 2>&1" BOGUS_EXIT]
if {$rc != 1} { fail "unknown command exited $rc, expected 1" }

# Nothing listens for remote logins.
if {[run {systemctl is-enabled -q sshd.service || systemctl is-enabled -q sshd.socket} SSH_ENABLED] == 0} { fail "SSH is enabled on the live system" }
if {[run {systemctl list-units --state=active --no-legend 'sshd*' | grep .} SSH_ACTIVE] == 0} { fail "an SSH service or socket is running" }
if {[run {ss -Hltn 'sport = :22' | grep .} PORT_22] == 0} { fail "something listens on port 22" }
if {[run {pacman -Q cloud-init >/dev/null 2>&1} CLOUD_INIT] == 0} { fail "cloud-init is on the image" }
if {[run {pacman -Q linux-firmware iwd wireless-regdb amd-ucode intel-ucode >/dev/null} HARDWARE] != 0} { fail "firmware or Wi-Fi packages are missing" }
if {[run {systemctl is-active -q iwd} IWD] != 0} { fail "the Wi-Fi service (iwd) is not running" }

# Wi-Fi, the way the README says it: two simulated radios, one of them an access
# point that hands out addresses.
if {[run {modprobe mac80211_hwsim radios=2 && for i in $(seq 30); do iwctl device list | grep -q wlan1 && break; sleep 1; done; iwctl device list | grep -q wlan1} RADIOS] != 0} {
    fail "iwd did not see the simulated radios"
}
if {[run {mkdir -p /run/systemd/network && printf '[Match]
Name=wlan1
[Network]
Address=10.42.0.1/24
DHCPServer=yes
' > /run/systemd/network/10-test-ap.network && networkctl reload} AP_ADDRESS] != 0} {
    fail "could not prepare the test access point"
}
if {[run {iwctl device wlan1 set-property Mode ap && sleep 2 && iwctl ap wlan1 start muthur-test muthur-wifi-pw && sleep 3} AP_START] != 0} {
    fail "could not start the test access point"
}
if {[run {iwctl station wlan0 scan; sleep 10; iwctl --passphrase muthur-wifi-pw station wlan0 connect muthur-test} WIFI_JOIN] != 0} {
    fail "iwctl could not join the Wi-Fi network"
}
if {[run {for i in $(seq 60); do ip -4 addr show wlan0 | grep -q 'inet 10\.42\.' && break; sleep 1; done; ip -4 addr show wlan0 | grep -q 'inet 10\.42\.'} WIFI_ADDRESS] != 0} {
    fail "no address on the Wi-Fi network"
}

send "poweroff\r"
expect { eof {} timeout { fail "did not power off" } }
send_user "\nISO TEST PASSED\n"
EXPECT
