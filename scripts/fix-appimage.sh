#!/bin/bash
# Takes the Wayland libraries out of an AppImage, so it uses those of the system.
#
# The bundled ones come from the machine that built the AppImage. Newer graphics
# drivers do not work with them, and MUTHUR stops with "Could not create default
# EGL display: EGL_BAD_PARAMETER", for example on Arch. Tauri has no setting to
# leave libraries out.
#
# Usage: scripts/fix-appimage.sh <file.AppImage>   (needs mksquashfs)

set -euo pipefail

[ -f "${1:-}" ] || { echo "Usage: $0 <file.AppImage>" >&2; exit 2; }
command -v mksquashfs >/dev/null || { echo "mksquashfs is missing (package squashfs-tools)" >&2; exit 1; }

image="$(readlink -f "$1")"
work="$(mktemp -d)"
trap 'rm -rf -- "$work"' EXIT

chmod +x "$image"
# An AppImage is a small starter program followed by a compressed folder.
offset="$("$image" --appimage-offset)"
(cd "$work" && "$image" --appimage-extract >/dev/null)

removed="$(find "$work/squashfs-root/usr/lib" -name 'libwayland-*.so*' -print -delete | wc -l)"
[ "$removed" -gt 0 ] || { echo "No Wayland libraries found in $image" >&2; exit 1; }

head -c "$offset" "$image" > "$work/new"
mksquashfs "$work/squashfs-root" "$work/files" -root-owned -noappend -comp gzip -quiet -no-progress
cat "$work/files" >> "$work/new"
chmod +x "$work/new"
"$work/new" --appimage-offset >/dev/null
mv "$work/new" "$image"
echo "Removed $removed Wayland libraries from $(basename "$image")"
