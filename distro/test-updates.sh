#!/usr/bin/env bash
# Tests the signed updates with the real pacman, on a system in a folder: a good
# update arrives, everything unsigned, changed or signed by somebody else is
# refused and changes nothing, an update can be taken back, and a new key takes
# over from the old one. Takes about a minute, needs no virtual machine; what a
# whole computer does is tested by distro/test-install.sh.
#
#   distro/test-updates.sh        on Arch Linux, as root, with python installed
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
WORK="$(mktemp -d)"
chmod 755 "$WORK"
PORT="${PORT:-8017}"
SERVER_PID=""
trap '[ -z "$SERVER_PID" ] || kill "$SERVER_PID"; rm -rf "$WORK"' EXIT
fail() { echo "TEST FAILED: $*" >&2; exit 1; }
pass() { echo "ok - $*"; }
[ "$(id -u)" -eq 0 ] || fail "run as root"

# A package made by hand: name, version, one file.
small_package() {
    local root="$WORK/small"
    rm -rf "$root"; mkdir -p "$root" "$4"
    printf 'pkgname = %s\npkgbase = %s\npkgver = %s\npkgdesc = test\nurl = https://example.invalid\nbuilddate = 1\npackager = test\nsize = 1\narch = any\n' \
        "$1" "$1" "$2" > "$root/.PKGINFO"
    install -Dm644 <(echo "$2") "$root/$3"
    (cd "$root" && bsdtar --uid 0 --gid 0 -cf - .PKGINFO "${3%%/*}" | zstd -q -f -o "$4/$1-$2-any.pkg.tar.zst")
}

# The system: a root folder with its own database, cache and keys.
ROOT="$WORK/root"
mkdir -p "$ROOT"/var/lib/pacman "$ROOT"/var/cache/pacman/pkg "$ROOT"/etc/pacman.d/gnupg "$WORK/bin" "$WORK/core"
chmod 755 "$ROOT/etc/pacman.d/gnupg"
small_package archlinux-keyring 1-1 usr/share/arch-keys "$WORK/core"
small_package pacman 7-1 usr/share/stands-for-pacman "$WORK/core"
repo-add -q "$WORK/core/core.db.tar.gz" "$WORK"/core/*.zst
cat > "$WORK/pacman.conf" <<END
[options]
RootDir = $ROOT
DBPath = $ROOT/var/lib/pacman
CacheDir = $ROOT/var/cache/pacman/pkg
GPGDir = $ROOT/etc/pacman.d/gnupg
LogFile = $WORK/pacman.log
Architecture = auto
DownloadUser = alpm
DisableSandbox
SigLevel = Required DatabaseOptional
LocalFileSigLevel = Optional
[core]
SigLevel = Never
Server = file://$WORK/core
END
for tool in pacman pacman-conf; do
    printf '#!/bin/sh\nexec /usr/bin/%s --config %s "$@"\n' "$tool" "$WORK/pacman.conf" > "$WORK/bin/$tool"
    chmod +x "$WORK/bin/$tool"
done
export PATH="$WORK/bin:$PATH" MUTHUR_UPDATE_STATE="$WORK/state" MUTHUR_PACKAGE_CACHE="$ROOT/var/cache/pacman/pkg"
update() { "$HERE/../packaging/bin/muthur-update" --yes "$@" </dev/null; }
version() { pacman -Q "$1" | cut -d' ' -f2; }

"$HERE/make-test-repos.sh" keys "$WORK/test" "http://127.0.0.1:$PORT/current"
small_package muthur-cli-git 0.2.0.r1.gabc-1 usr/share/muthur/program "$WORK/base"
"$HERE/make-test-repos.sh" repos "$WORK/test" "$WORK/base/"*.zst
pacman -U --noconfirm "$WORK"/core/pacman-*.zst "$WORK"/base/*.zst "$WORK"/test/packages/muthur-keyring-1-*.zst >/dev/null 2>&1
# The package's own script needs a shell inside the folder, so its work is done
# from here. tests/unit/keyring-package.test.cjs and test-install.sh run it.
echo "Include = $ROOT/etc/pacman.d/muthur-repo.conf" >> "$WORK/pacman.conf"
populate() {
    pacman-key --config "$WORK/pacman.conf" --gpgdir "$ROOT/etc/pacman.d/gnupg" --populate-from "$ROOT/usr/share/pacman/keyrings" --populate muthur
}
pacman-key --config "$WORK/pacman.conf" --gpgdir "$ROOT/etc/pacman.d/gnupg" --init >/dev/null 2>&1
populate >/dev/null 2>&1
(cd "$WORK/test/www" && exec python3 -m http.server --bind 127.0.0.1 "$PORT" >"$WORK/server.log" 2>&1) &
SERVER_PID=$!
for _ in $(seq 50); do curl -s "http://127.0.0.1:$PORT/" >/dev/null && break; sleep 0.1; done
serve() { ln -sfn "$1" "$WORK/test/www/current"; rm -f "$ROOT"/var/lib/pacman/sync/muthur.*; }

START="$(version muthur-cli-git)"
# case, and what pacman has to say about it
refused() {
    local case="$1" reason="$2" output
    serve "$case"
    rm -f "$ROOT"/var/cache/pacman/pkg/*
    if output="$(LC_ALL=C update 2>&1)"; then fail "$case was accepted: $output"; fi
    grep -qE "$reason" <<< "$output" || fail "$case was refused for another reason: $output"
    grep -q "nothing was changed" <<< "$output" || fail "$case: the user is not told that nothing was changed: $output"
    [ "$(version muthur-cli-git)" = "$START" ] || fail "$case changed the installed package"
    [ -z "$(ls "$WORK/state")" ] || fail "$case left an update to take back"
    # The way round the list: the package by its address. Here nothing but its
    # own signature can find it out.
    if [[ "$case" != *-list ]]; then
        rm -f "$ROOT"/var/cache/pacman/pkg/*
        if output="$(LC_ALL=C pacman -U --noconfirm "http://127.0.0.1:$PORT/$case/muthur-cli-git-99.1-1-any.pkg.tar.zst" 2>&1 </dev/null)"; then
            fail "$case: the package could be installed by its address"
        fi
        grep -qE "PGP signature|unknown public key|\.sig'|required signature|could not be looked up|unknown trust" <<< "$output" || fail "$case, by its address, was refused for another reason: $output"
    fi
    pass "refused: $case"
}
refused unsigned "failed retrieving file .*\.sig|missing required signature"
refused tampered "invalid or corrupted package \(checksum\)"
refused stranger "unknown|invalid or corrupted database \(PGP signature\)"
refused strange-package "required key missing|invalid or corrupted package \(PGP signature\)"
refused unsigned-list "failed retrieving file 'muthur.db.sig'|missing required signature"
refused tampered-list "invalid or corrupted database \(PGP signature\)"
# pacman offers to fetch keys that it does not know. Having one is not trusting it.
gpg --homedir "$WORK/test/gnupg" --armor --export stranger > "$WORK/stranger.asc"
pacman-key --config "$WORK/pacman.conf" --gpgdir "$ROOT/etc/pacman.d/gnupg" --add "$WORK/stranger.asc" >/dev/null 2>&1
refused stranger "unknown trust|invalid or corrupted database \(PGP signature\)"
refused strange-package "unknown trust|invalid or corrupted package \(PGP signature\)"

serve good
# The refused package may still lie in this computer's store: pacman throws it
# out, and the next try has to work.
output="$(update 2>&1 || update 2>&1)" || fail "the good update was refused: $output"
[ "$(version muthur-cli-git)" = 99.1-1 ] || fail "the good update did not arrive"
[ "$(cat "$ROOT/usr/share/muthur/update-test")" = 99.1-1 ] || fail "the new file is not there"
pass "a signed update arrives"
update >/dev/null 2>&1 || fail "nothing to update is an error"
[ "$(update --list | wc -l)" = 1 ] || fail "an update that did nothing can be taken back"

# The old version is not in this computer's store: it comes from the repository.
! ls "$ROOT"/var/cache/pacman/pkg/muthur-cli-git-0.2.0* >/dev/null 2>&1 || fail "the store holds the old package"
rm "$WORK/test/www/good/muthur-cli-git-$START-any.pkg.tar.zst.sig"
! update --undo >/dev/null 2>&1 || fail "an unsigned old package was taken for going back"
[ "$(version muthur-cli-git)" = 99.1-1 ] || fail "the refused way back changed something"
"$HERE/make-test-repos.sh" repos "$WORK/test" "$WORK/base/"*.zst
serve good
# A bad mirror can leave a file in the store that nobody signed, under the name
# of the package that --undo looks for.
small_package muthur-cli-git "$START" usr/share/muthur/planted "$WORK/planted"
rm -f "$ROOT"/var/cache/pacman/pkg/*
cp "$WORK"/planted/*.zst "$ROOT/var/cache/pacman/pkg/"
update --undo >/dev/null 2>&1 || true
[ ! -e "$ROOT/usr/share/muthur/planted" ] || fail "going back installed a file from the store that nobody signed"
if [ "$(version muthur-cli-git)" = "$START" ]; then
    # It went back past the planted file. Once more forward, for what follows.
    rm -f "$ROOT"/var/cache/pacman/pkg/*
    update >/dev/null 2>&1 || fail "the update did not arrive again"
fi
# A good signature on another version than the one that is wanted.
rm -f "$ROOT"/var/cache/pacman/pkg/*
mkdir "$WORK/aside"; mv "$WORK/test/www/good/muthur-cli-git-$START-any.pkg.tar.zst"* "$WORK/aside/"
for end in "" .sig; do cp "$WORK/test/older/"*.zst"$end" "$WORK/test/www/good/muthur-cli-git-$START-any.pkg.tar.zst$end"; done
if output="$(update --undo 2>&1)"; then fail "going back took a version that was not asked for"; fi
grep -q "not the ones that were asked for, nothing was changed" <<< "$output" || fail "another version was refused for another reason: $output"
[ "$(version muthur-cli-git)" = 99.1-1 ] || fail "going back to a wrong version changed something"
mv -f "$WORK"/aside/* "$WORK/test/www/good/"
rm -f "$ROOT"/var/cache/pacman/pkg/*

output="$(update --undo 2>&1)" || fail "the update could not be taken back: $output"
[ "$(version muthur-cli-git)" = "$START" ] || fail "going back did not bring the old version"
[ ! -e "$ROOT/usr/share/muthur/update-test" ] || fail "a file of the new version is left"
! update --undo >/dev/null 2>&1 || fail "there was one update, and two could be taken back"
pass "an update is taken back, with signatures checked"

# Made anew above: not the same files as the ones in the store.
rm -f "$ROOT"/var/cache/pacman/pkg/*
serve after-rotation
! update >/dev/null 2>&1 || fail "a key that nobody announced was accepted"
serve rotated
output="$(update 2>&1)" || fail "the new keyring did not arrive: $output"
[ "$(version muthur-keyring)" = 2-1 ] || fail "the keyring is still the old one"
populate >/dev/null 2>&1
serve after-rotation
output="$(update 2>&1)" || fail "the announced key is not accepted: $output"
[ "$(version muthur-cli-git)" = 99.2-1 ] || fail "the update of the new key did not arrive"
pass "a new key takes over from the old one"
serve old-keyring
update >/dev/null 2>&1 || true
[ "$(version muthur-keyring)" = 2-1 ] || fail "an old list brought the old keys back"
pass "an old list does not bring old keys back"

pacman -U --noconfirm "$WORK"/test/packages/muthur-keyring-3-*.zst >/dev/null 2>&1
populate >/dev/null 2>&1
rm -f "$ROOT"/var/cache/pacman/pkg/*
serve after-rotation
for case in good after-rotation; do
    package="$(basename "$WORK/test/www/$case"/muthur-cli-git-99.*.zst)"
    output="$(LC_ALL=C pacman -U --noconfirm "http://127.0.0.1:$PORT/$case/$package" 2>&1 </dev/null)" && taken=yes || taken=no
    case "$case $taken" in
        "good yes") fail "a key whose trust was taken back is accepted" ;;
        "after-rotation no") fail "the key that stays is not accepted any more: $output" ;;
        "good no") grep -q "PGP signature" <<< "$output" || fail "the stolen key was refused for another reason: $output" ;;
    esac
done
pass "trust in a stolen key can be taken back"
# The owner's way: the real script for the key, and a signing machine that has
# the subkey only.
export MUTHUR_SIGNING_PASSPHRASE="only for this test"
"$HERE/../packaging/arch/new-signing-key.sh" "$WORK/owner" >/dev/null 2>&1 || fail "no signing key was made"
export GNUPGHOME="$WORK/signing-machine"
install -dm700 "$GNUPGHOME"
gpg --batch --quiet --pinentry-mode loopback --passphrase-fd 3 --import "$WORK/owner/signing-subkey.asc" 3<<< "$MUTHUR_SIGNING_PASSPHRASE"
gpg --batch --with-colons --list-secret-keys | grep -q '^sec:.*:#:' || fail "the signing machine got the whole key"
gpgconf --kill all
owner="$(gpg --batch --with-colons --list-keys | awk -F: '$1 == "fpr" { print $10; exit }')"
"$HERE/../packaging/arch/make-repo.sh" --packages "$WORK/base" --out "$WORK/owner-repo" --key "$owner" </dev/null >/dev/null ||
    fail "the signing subkey cannot make a repository"
! "$HERE/../packaging/arch/make-repo.sh" --packages "$WORK/base" --out "$WORK/test/www/good" --key "$owner" >/dev/null 2>&1 ||
    fail "somebody else's repository was added to"
pass "a key made by new-signing-key.sh signs a repository with its subkey alone"

# Publishing again. $1: new packages, and whatever else make-repo.sh takes.
publish() { "$HERE/../packaging/arch/make-repo.sh" --packages "$1" --out "$WORK/owner-repo" --key "$owner" "${@:2}" </dev/null 2>&1; }
lists() { bsdtar -tf "$WORK/owner-repo/muthur.db" | grep -qx "$1/"; }
output="$(publish "$WORK/base")" || fail "the same packages cannot be published again: $output"
# The same files, built at another time.
small_package muthur-keyring 1-1 usr/share/keyring "$WORK/k1"
sed -i 's/^builddate = .*/builddate = 2/' "$WORK/small/.PKGINFO"
mkdir "$WORK/k2"; (cd "$WORK/small" && bsdtar --uid 0 --gid 0 -cf - .PKGINFO usr | zstd -q -o "$WORK/k2/muthur-keyring-1-1-any.pkg.tar.zst")
output="$(publish "$WORK/k1")" || fail "a second package cannot be published: $output"
output="$(publish "$WORK/k2")" || fail "an unchanged package that was built again stops publishing: $output"
echo other > "$WORK/small/usr/share/keyring"
rm "$WORK"/k2/*; (cd "$WORK/small" && bsdtar --uid 0 --gid 0 -cf - .PKGINFO usr | zstd -q -o "$WORK/k2/muthur-keyring-1-1-any.pkg.tar.zst")
! publish "$WORK/k2" >/dev/null || fail "a version that is out was changed"
pass "publishing again keeps what is out"
# An upload that broke off: no list, and a package without its signature.
small_package muthur-cli-git 0.2.0.r2.gabc-1 usr/share/muthur/program "$WORK/next"
rm "$WORK/owner-repo"/muthur.db*
cp "$WORK"/next/*.zst "$WORK/owner-repo/"
output="$(publish "$WORK/next")" || fail "a half published repository cannot be repaired: $output"
lists muthur-cli-git-0.2.0.r2.gabc-1 && lists muthur-keyring-1-1 || fail "the repaired list is not complete"
pass "a half published repository is repaired"
# Another key takes the repository over.
old_owner="$owner"
gpg --batch --quiet --pinentry-mode loopback --passphrase-fd 3 --quick-generate-key next-owner ed25519 cert,sign 1y 3<<< "$MUTHUR_SIGNING_PASSPHRASE" 2>/dev/null
owner="$(gpg --batch --with-colons --list-keys next-owner | awk -F: '$1 == "fpr" { print $10; exit }')"
! publish "$WORK/next" >/dev/null || fail "packages of an unannounced key were taken over"
output="$(publish "$WORK/next" --old-key "$old_owner")" || fail "the new key cannot take the repository over: $output"
gpgconf --kill all
pass "a new key takes a repository over when it is told the old one"
echo "UPDATE TEST PASSED"
