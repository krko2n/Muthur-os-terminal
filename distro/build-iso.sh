#!/usr/bin/env bash
# Builds a MUTHUR OS live ISO.
#
# Runs on Arch Linux as root with archiso and grub installed.
#   distro/build-iso.sh --packages <dir-with-muthur-*.pkg.tar.zst> [--preset bare-core|session|kiosk]
#                       [--out <dir>] [--work <dir>]
#
# Presets: bare-core (default) is terminal-only with no GUI toolkit; session
# boots straight into the MUTHUR desktop in the cage compositor; kiosk is the
# session preset locked down with packaging/kiosk (no VT switching, SysRq or
# power/suspend keys, no serial root login).
#
# The repo keeps only MUTHUR's overlay (distro/profile); it is applied on top
# of the upstream archiso "baseline" profile so Arch's boot files stay current.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROFILE_SRC="$SCRIPT_DIR/profile"
BASELINE="/usr/share/archiso/configs/baseline"
PACKAGES_DIR=""
OUT_DIR="$PWD/out"
PRESET="bare-core"
WORK_DIR="${TMPDIR:-/tmp}/muthur-iso-work"

usage() {
    sed -n '2,9p' "$0" | sed 's/^# \{0,1\}//'
}

while [ "$#" -gt 0 ]; do
    case "$1" in
        --packages) PACKAGES_DIR="$2"; shift 2 ;;
        --out) OUT_DIR="$2"; shift 2 ;;
        --preset) PRESET="$2"; shift 2 ;;
        --work) WORK_DIR="$2"; shift 2 ;;
        -h|--help) usage; exit 0 ;;
        *) echo "Unknown option: $1" >&2; usage >&2; exit 1 ;;
    esac
done

die() { echo "build-iso: $*" >&2; exit 1; }

[ "$(id -u)" -eq 0 ] || die "must run as root (mkarchiso needs it)"
command -v mkarchiso >/dev/null || die "archiso is not installed (pacman -S archiso grub)"
command -v grub-install >/dev/null || die "grub is not installed; the UEFI boot mode needs it (pacman -S grub)"
[ -d "$BASELINE" ] || die "archiso baseline profile not found at $BASELINE"
[ -n "$PACKAGES_DIR" ] || die "--packages <dir> is required (build them with makepkg in packaging/arch)"
PACKAGES_DIR="$(cd "$PACKAGES_DIR" && pwd)"
for package in muthur-cli-git muthur-console-git; do
    compgen -G "$PACKAGES_DIR/$package-[0-9]*.pkg.tar.zst" >/dev/null \
        || die "no $package package in $PACKAGES_DIR"
done
case "$PRESET" in
    bare-core) ISO_NAME="muthur-os"; ISO_APP="MUTHUR OS live (Bare Core)" ;;
    session)
        ISO_NAME="muthur-os-session"; ISO_APP="MUTHUR OS live (Terminal + Session)"
        compgen -G "$PACKAGES_DIR/muthur-os-terminal-git-0*.pkg.tar.zst" >/dev/null \
            || die "the session preset needs the muthur-os-terminal-git package in $PACKAGES_DIR" ;;
    kiosk)
        ISO_NAME="muthur-os-kiosk"; ISO_APP="MUTHUR OS live (Kiosk)"
        compgen -G "$PACKAGES_DIR/muthur-os-terminal-git-0*.pkg.tar.zst" >/dev/null \
            || die "the kiosk preset needs the muthur-os-terminal-git package in $PACKAGES_DIR" ;;
    *) die "unknown preset '$PRESET' (bare-core, session, kiosk)" ;;
esac

PROFILE="$WORK_DIR/profile"
REPO="$WORK_DIR/repo"
rm -rf "${WORK_DIR:?}"
mkdir -p "$PROFILE" "$REPO" "$OUT_DIR"

echo ">> Local package repository"
cp "$PACKAGES_DIR"/muthur-*.pkg.tar.zst "$REPO/"
rm -f "$REPO"/*-debug-*.pkg.tar.zst
repo-add -q "$REPO/muthur.db.tar.gz" "$REPO"/*.pkg.tar.zst

echo ">> Profile: archiso baseline + MUTHUR overlay (preset: $PRESET)"
cp -a "$BASELINE"/. "$PROFILE"/
cp -a "$PROFILE_SRC/airootfs"/. "$PROFILE/airootfs"/
# The baseline is made for cloud virtual machines: it starts an SSH server that
# takes passwords, and cloud-init. Neither belongs on somebody's computer. SSH
# stays installed, switched off; cloud-init is left out altogether.
sed -i '/^cloud-init$/d' "$PROFILE/packages.x86_64"
find "$PROFILE/airootfs/etc/systemd/system" \( -name 'sshd*' -o -name 'cloud-*' \) -prune -exec rm -rf {} +
grep -v '^\s*#' "$PROFILE_SRC/packages.x86_64.extra" | sed '/^\s*$/d' >> "$PROFILE/packages.x86_64"
if compgen -G "$REPO/muthur-keyring-[0-9]*.pkg.tar.zst" >/dev/null; then
    echo muthur-keyring >> "$PROFILE/packages.x86_64"
else
    echo ">> No muthur-keyring package: systems installed from this image cannot update MUTHUR itself"
fi
if [ "$PRESET" != "bare-core" ]; then
    # Kiosk builds on the session preset.
    PRESET_DIR="$SCRIPT_DIR/presets/session"
    cp -a "$PRESET_DIR/airootfs"/. "$PROFILE/airootfs"/
    # Single source for the hardening: packaging/kiosk (also used on installed systems).
    KIOSK_SRC="$SCRIPT_DIR/../packaging/kiosk"
    # With these muthur-install turns the image into any of the three editions:
    # what to remove for terminal only, and what to add for a kiosk.
    EDITIONS="$PROFILE/airootfs/usr/share/muthur/editions"
    mkdir -p "$EDITIONS"
    grep -v '^\s*#' "$PRESET_DIR/packages.x86_64.extra" | sed '/^\s*$/d' > "$EDITIONS/desktop-packages"
    cat "$EDITIONS/desktop-packages" >> "$PROFILE/packages.x86_64"
    install -Dm644 -t "$EDITIONS/kiosk" "$KIOSK_SRC/muthur-kiosk.conf" "$KIOSK_SRC/99-muthur-kiosk.conf"
fi
if [ "$PRESET" = "kiosk" ]; then
    install -Dm644 "$KIOSK_SRC/muthur-kiosk.conf" "$PROFILE/airootfs/etc/systemd/logind.conf.d/muthur-kiosk.conf"
    install -Dm644 "$KIOSK_SRC/99-muthur-kiosk.conf" "$PROFILE/airootfs/etc/sysctl.d/99-muthur-kiosk.conf"
    # No root shell on the serial console of a kiosk, and no passwordless root
    # login anywhere (archiso live media ships root with an empty password).
    # greetd still starts MUTHUR as root; it does not use the password.
    rm -rf "$PROFILE/airootfs/etc/systemd/system/serial-getty@ttyS0.service.d"
    rm -f "$PROFILE/airootfs/etc/muthur/live-autologin"
    sed -i 's/^root::/root:!*:/' "$PROFILE/airootfs/etc/shadow"
    grep -q '^root:!\*:' "$PROFILE/airootfs/etc/shadow" || die "could not lock the root password"
fi
# The packages themselves, for muthur-install to keep on the disk: the way back
# from the first update. Only signed ones are of use there.
for file in "$REPO"/muthur-*.pkg.tar.zst; do
    case "$PRESET $file" in "bare-core "*/muthur-os-terminal-*) continue ;; esac
    if [ -f "$PACKAGES_DIR/$(basename "$file").sig" ]; then
        install -Dm644 -t "$PROFILE/airootfs/usr/share/muthur/packages" "$file" "$PACKAGES_DIR/$(basename "$file").sig"
    fi
done
sort -u -o "$PROFILE/packages.x86_64" "$PROFILE/packages.x86_64"

# Local repo first so pacman resolves muthur-* from it.
sed -i "/^\[core\]/i [muthur]\nSigLevel = Optional TrustAll\nServer = file://$REPO\n" "$PROFILE/pacman.conf"

# Identity.
sed -i \
    -e "s/^iso_name=.*/iso_name=\"$ISO_NAME\"/" \
    -e 's/^iso_label=.*/iso_label="MUTHUR_$(date --date="@${SOURCE_DATE_EPOCH:-$(date +%s)}" +%Y%m)"/' \
    -e 's/^iso_publisher=.*/iso_publisher="MUTHUR Development <https:\/\/github.com\/krko2n\/Muthur-os-terminal>"/' \
    -e "s/^iso_application=.*/iso_application=\"$ISO_APP\"/" \
    "$PROFILE/profiledef.sh"

# Serial console on every boot entry, so the ISO is usable (and testable)
# headless as well as on a screen.
CONSOLE_ARGS="console=tty0 console=ttyS0,115200"
sed -i "s|^\(\s*APPEND .*\)$|\1 $CONSOLE_ARGS|" "$PROFILE"/syslinux/*.cfg
sed -i "s|^\(\s*linux .*vmlinuz.*\)$|\1 $CONSOLE_ARGS|" "$PROFILE"/grub/*.cfg
sed -i "s|^\(options .*\)$|\1 $CONSOLE_ARGS|" "$PROFILE"/efiboot/loader/entries/*.conf

# The executable in the overlay.
sed -i "s|^file_permissions=(|file_permissions=(\n  [\"/usr/local/bin/muthur-install\"]=\"0:0:755\"|" "$PROFILE/profiledef.sh"

echo ">> mkarchiso"
mkarchiso -v -w "$WORK_DIR/build" -o "$OUT_DIR" "$PROFILE"

ISO="$(ls -t "$OUT_DIR"/"$ISO_NAME"-2*.iso | head -1)"
sha256sum "$ISO" > "$ISO.sha256"
echo ">> Built $ISO ($(du -h "$ISO" | cut -f1))"
