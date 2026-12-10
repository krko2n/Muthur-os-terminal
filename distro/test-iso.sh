#!/usr/bin/env bash
# Boots a MUTHUR OS ISO in QEMU on a serial console and checks the terminal-only
# promise: it logs in, shows the MUTHUR banner, 'muthur doctor' passes, the
# offline manual answers, and no GUI toolkit is installed. For a kiosk image it
# checks the opposite: the serial console must refuse a root login.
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

send "poweroff\r"
expect { eof {} timeout { fail "did not power off" } }
send_user "\nISO TEST PASSED\n"
EXPECT
