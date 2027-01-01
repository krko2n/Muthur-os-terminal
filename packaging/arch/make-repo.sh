#!/usr/bin/env bash
# Signs packages and makes, or adds to, the repository that installed systems
# update from. Runs on Arch Linux, not as root. See docs/UPDATES.md.
#
#   packaging/arch/make-repo.sh --packages <dir> --out <repo dir> --key <fingerprint> [--keep 5]
#                              [--old-key <fingerprint>]
#
# <repo dir> may hold the present repository: every package there has to carry a
# good signature of the same key, or of --old-key, and is then signed anew. The
# list of packages is made from them each time, so a list that was lost or left
# half published is repaired. The last --keep versions of every package stay
# there, so that a bad update can be undone. The key is taken from
# the gpg keyring of whoever runs this; MUTHUR_SIGNING_PASSPHRASE unlocks it
# where nobody can be asked. Nothing is uploaded.
set -euo pipefail

PACKAGES="" OUT="" KEY="" OLD_KEY="" KEEP=5
die() { echo "make-repo: $*" >&2; exit 1; }
while [ "$#" -gt 0 ]; do
    case "$1" in
        --packages) PACKAGES="$2"; shift 2 ;;
        --out) OUT="$2"; shift 2 ;;
        --key) KEY="$2"; shift 2 ;;
        --old-key) OLD_KEY="$2"; shift 2 ;;
        --keep) KEEP="$2"; shift 2 ;;
        -h|--help) sed -n '2,16p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) die "unknown option: $1" ;;
    esac
done
[ -d "$PACKAGES" ] || die "--packages <dir> is required"
[ -n "$OUT" ] || die "--out <dir> is required"
# A whole fingerprint: short ids can be forged.
[[ "$KEY" =~ ^[0-9A-Fa-f]{40}$ ]] || die "--key needs the 40 characters of the key's fingerprint"
[[ "$KEEP" =~ ^[1-9][0-9]*$ ]] || die "--keep needs a number from 1"
[[ "$OLD_KEY" =~ ^([0-9A-Fa-f]{40})?$ ]] || die "--old-key needs the 40 characters of the key's fingerprint"
KEY="${KEY^^}"
OLD_KEY="${OLD_KEY^^}"
command -v repo-add >/dev/null || die "repo-add is not installed (it is part of pacman)"

sign() {
    rm -f "$1.sig"
    if [ -n "${MUTHUR_SIGNING_PASSPHRASE:-}" ]; then
        gpg --batch --quiet --pinentry-mode loopback --passphrase-fd 3 --local-user "$KEY" \
            --no-armor --detach-sign "$1" 3<<< "$MUTHUR_SIGNING_PASSPHRASE"
    else
        gpg --quiet --local-user "$KEY" --no-armor --detach-sign "$1"
    fi
}
# What a package puts on a disk, without the date it was built at.
contents() {
    bsdtar -cf - --format=mtree --options='!all,type,mode,uid,gid,size,link,sha256' \
        --exclude .PKGINFO --exclude .BUILDINFO --exclude .MTREE "@$1" | sort
}
# $2 is signed: good, and made by the key $1 or a subkey of it (the last
# field of VALIDSIG is the primary key).
signed_by() {
    [ -n "$1" ] && gpg --status-fd 1 --verify "$2.sig" "$2" 2>/dev/null |
        awk -v key="$1" '$2 == "VALIDSIG" && $NF == key { good = 1 } END { exit !good }'
}

shopt -s nullglob
new=()
for file in "$PACKAGES"/muthur-*.pkg.tar.zst; do
    case "$file" in *-debug-*) ;; *) new+=("$file") ;; esac
done
[ "${#new[@]}" -gt 0 ] || die "no muthur packages in $PACKAGES"

mkdir -p "$OUT"
for file in "$OUT"/*.pkg.tar.zst; do
    if [ ! -e "$file.sig" ]; then
        # The rest of an upload that broke off. Nobody could install it.
        echo ">> $(basename "$file") has no signature: left out"
        rm -f "$file"
    elif ! signed_by "$KEY" "$file"; then
        signed_by "$OLD_KEY" "$file" || die "$(basename "$file") in $OUT is not signed by $KEY"
        sign "$file"
    fi
done

for file in "${new[@]}"; do
    name="$(basename "$file")"
    target="$OUT/$name"
    if [ ! -e "$target" ]; then
        cp "$file" "$target"
        sign "$target"
    elif [ "$(contents "$file")" = "$(contents "$target")" ] || [[ "$name" =~ \.r[0-9]+\.[0-9a-f]+- ]]; then
        # A version that is out never changes. One made from the same commit is
        # the same version, even if the compiler did not make the same bytes.
        echo ">> $name is published already"
    else
        die "$name is in the repository already, with other contents: raise its version"
    fi
done

# Old versions that go: newest first by the version numbers in the names.
declare -A seen=()
while read -r file; do
    base="$(basename "$file")"
    name="${base%-*-*-*}"
    seen[$name]=$(( ${seen[$name]:-0} + 1 ))
    [ "${seen[$name]}" -le "$KEEP" ] || rm -f "$file" "$file.sig"
done < <(printf '%s\n' "$OUT"/*.pkg.tar.zst | sort -rV)

# The list, from nothing. -p: an older version does not replace a newer one.
rm -f "$OUT"/muthur.{db,files}*
repo-add -q -p "$OUT/muthur.db.tar.gz" "$OUT"/*.pkg.tar.zst
# Plain files instead of repo-add's links, for places such as GitHub Releases.
for list in db files; do
    rm -f "$OUT/muthur.$list"
    mv -f "$OUT/muthur.$list.tar.gz" "$OUT/muthur.$list"
    sign "$OUT/muthur.$list"
done
rm -f "$OUT"/*.old
for file in "$OUT"/*.pkg.tar.zst "$OUT"/muthur.db "$OUT"/muthur.files; do
    signed_by "$KEY" "$file" || die "$(basename "$file") has no good signature of $KEY"
done
echo ">> Repository in $OUT, every file signed by $KEY:"
ls -1 "$OUT"
