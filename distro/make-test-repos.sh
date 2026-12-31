#!/usr/bin/env bash
# Makes throw-away signing keys, the muthur-keyring package that trusts one of
# them, and repositories for the update tests: a good one and ones that must be
# refused. Runs on Arch Linux as root. For tests only: the keys are made here
# and never leave <out>.
#
#   distro/make-test-repos.sh keys <out> <server address>
#       <out>/packages/muthur-keyring-1-1-any.pkg.tar.zst, to put on an ISO
#   distro/make-test-repos.sh repos <out> <muthur-cli-git package>
#       <out>/www/<case>/ with that package one version newer:
#         good            signed by the trusted key
#         unsigned        the package has no signature
#         tampered        the package was changed after it was signed
#         stranger        the package and the list are signed by another key
#         strange-package only the package is signed by another key
#         unsigned-list   the list of packages has no signature
#         tampered-list   the list was changed after it was signed
#         rotated         good, and a new muthur-keyring that adds a second key
#         old-keyring     good, with muthur-keyring 1
#         after-rotation  signed by that second key only
#       <out>/packages/muthur-keyring-3-1-any.pkg.tar.zst, which takes the trust
#       in the first key back
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
MODE="${1:?usage: distro/make-test-repos.sh keys|repos <out> ...}"
mkdir -p "$2"
OUT="$(cd "$2" && pwd)"
SERVER_FILE="$OUT/server"
export GNUPGHOME="$OUT/gnupg"

fingerprint() { gpg --batch --with-colons --list-keys "$1" | awk -F: '$1 == "fpr" { print $10; exit }'; }

# As docs/UPDATES.md has it: a primary key that signs keys, and a subkey that
# signs packages.
new_key() {
    gpg --batch --quiet --no-auto-check-trustdb --passphrase '' --quick-generate-key "$1" ed25519 cert 1y
    gpg --batch --quiet --no-auto-check-trustdb --passphrase '' --quick-add-key "$(fingerprint "$1")" ed25519 sign 1y
}

# muthur-keyring <version> with the public keys named after it, and without
# trust in the fingerprint in REVOKED. makepkg refuses to run as root.
keyring_package() {
    local version="$1" name; shift
    local build="$OUT/build-keyring"
    rm -rf "$build"
    mkdir -p "$build/keys" "$OUT/packages"
    cp "$HERE"/../packaging/arch/muthur-keyring/{PKGBUILD,muthur-keyring.install} "$build/"
    sed -i "s/^pkgver=.*/pkgver=$version/" "$build/PKGBUILD"
    for name in "$@"; do gpg --batch --armor --export "$name" > "$build/keys/$name.asc"; done
    [ -z "${REVOKED:-}" ] || echo "$REVOKED" > "$build/keys/revoked"
    chown -R nobody "$build"
    (cd "$build" && runuser -u nobody -- env -u GNUPGHOME HOME="$build" \
        MUTHUR_UPDATE_SERVER="$(cat "$SERVER_FILE")" makepkg --nodeps --noconfirm >/dev/null 2>"$OUT/makepkg.log") ||
        { cat "$OUT/makepkg.log" >&2; exit 1; }
    cp "$build/muthur-keyring-$version-1-any.pkg.tar.zst" "$OUT/packages/"
}

# The package $1 as version $2 in folder $3. It holds one file more, so that a
# test can see that it is the new one.
newer_package() {
    local name arch root
    root="$(mktemp -d)"
    bsdtar -xpf "$1" -C "$root"
    name="$(sed -n 's/^pkgname = //p' "$root/.PKGINFO")"
    arch="$(sed -n 's/^arch = //p' "$root/.PKGINFO")"
    sed -i "s/^pkgver = .*/pkgver = $2/" "$root/.PKGINFO"
    rm -f "$root/.MTREE"
    install -Dm644 <(echo "$2") "$root/usr/share/muthur/update-test"
    mkdir -p "$3"
    (cd "$root" && bsdtar --uid 0 --gid 0 -cf - .PKGINFO $(ls -A | grep -vx .PKGINFO) | zstd -q -1 -f -o "$3/$name-$2-$arch.pkg.tar.zst")
    rm -rf "$root"
}

repo() { "$HERE/../packaging/arch/make-repo.sh" --packages "$1" --out "$2" --key "$3" >/dev/null; }
sign_as() { gpg --batch --yes --quiet --local-user "$1" --no-armor --detach-sign "$2"; }

case "$MODE" in
    keys)
        [ ! -e "$GNUPGHOME" ] || { echo "make-test-repos: $OUT has keys already" >&2; exit 1; }
        install -dm700 "$GNUPGHOME"
        echo "${3:?the server address is missing}" > "$SERVER_FILE"
        for name in trusted second stranger; do new_key "$name"; done
        keyring_package 1 trusted
        gpgconf --kill all
        ;;
    repos)
        package="$(realpath "${3:?a muthur-cli-git package is missing}")"
        trusted="$(fingerprint trusted)"; second="$(fingerprint second)"; stranger="$(fingerprint stranger)"
        www="$OUT/www"
        rm -rf "$www" "$OUT/new"
        # Higher than any version that is made from the sources.
        newer_package "$package" 99.1-1 "$OUT/new/1"
        newer_package "$package" 99.2-1 "$OUT/new/2"
        file="$(basename "$OUT"/new/1/*.zst)"

        # The version that is installed stays available, for going back.
        mkdir -p "$OUT/new/0"; cp "$package" "$OUT/new/0/"
        repo "$OUT/new/0" "$www/good" "$trusted"
        repo "$OUT/new/1" "$www/good" "$trusted"

        for case in unsigned tampered strange-package unsigned-list tampered-list; do cp -r "$www/good" "$www/$case"; done
        rm "$www/unsigned/$file.sig"
        # The size stays right, so that it is the signature that finds it out.
        printf 'X' | dd of="$www/tampered/$file" bs=1 seek="$(( $(stat -c %s "$www/tampered/$file") / 2 ))" conv=notrunc status=none
        sign_as "$stranger" "$www/strange-package/$file"
        rm "$www/unsigned-list/muthur.db.sig"
        # A list without a word about the change: another good list, whose
        # signature is not the one beside it.
        repo "$OUT/new/2" "$www/newer" "$trusted"
        cp "$www/newer/muthur.db" "$www/tampered-list/muthur.db"
        rm -rf "$www/newer"
        repo "$OUT/new/1" "$www/stranger" "$stranger"

        keyring_package 2 trusted second
        cp -r "$www/good" "$www/rotated"
        mkdir -p "$OUT/new/keyring"; mv "$OUT"/packages/muthur-keyring-2-*.zst "$OUT/new/keyring/"
        repo "$OUT/new/keyring" "$www/rotated" "$trusted"
        repo "$OUT/new/2" "$www/after-rotation" "$second"
        # A server that shows an old list again.
        mkdir "$OUT/new/old-keyring"; cp "$OUT"/packages/muthur-keyring-1-*.zst "$OUT/new/old-keyring/"
        repo "$OUT/new/old-keyring" "$www/old-keyring" "$trusted"
        # A good signature on an old version, to be passed off as another one.
        rm -rf "$OUT/older"
        newer_package "$package" 0.0.1-1 "$OUT/older"
        sign_as "$trusted" "$OUT"/older/*.zst
        # For the ISO: the version it installs, signed, for going back to it.
        cp "$www/good/$(basename "$package")"{,.sig} "$OUT/packages/"
        # The first key was stolen: only the second one is trusted.
        REVOKED="$trusted" keyring_package 3 second
        gpgconf --kill all
        chmod -R a+rX "$www"
        ;;
    *) echo "make-test-repos: unknown mode $MODE" >&2; exit 1 ;;
esac
