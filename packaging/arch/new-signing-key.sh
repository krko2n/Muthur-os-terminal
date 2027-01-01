#!/usr/bin/env bash
# Makes the key that MUTHUR's packages are signed with. For the owner, once, on
# their own computer: Linux, or "Git Bash" on Windows. See docs/UPDATES.md.
#
#   packaging/arch/new-signing-key.sh <new folder outside the repository>
#
# It writes into that folder:
#   muthur.asc            public. Goes to packaging/arch/muthur-keyring/keys/
#   signing-subkey.asc    SECRET. Signs packages; goes to the signing machine
#   whole-key-backup.asc  SECRET. Makes and withdraws signing keys; offline only
#   revoke.asc            SECRET. Withdraws the whole key when all else is lost
# The two secret keys are locked with the passphrase you choose.
set -euo pipefail

die() { echo "new-signing-key: $*" >&2; exit 1; }
OUT="${1:?usage: new-signing-key.sh <new folder outside the repository>}"
[ ! -e "$OUT" ] || die "$OUT is there already"
mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd)"
! git -C "$OUT" rev-parse --is-inside-work-tree >/dev/null 2>&1 ||
    { rmdir "$OUT"; die "that folder is inside a git repository, where a secret key must never be"; }
chmod 700 "$OUT"

PASSPHRASE="${MUTHUR_SIGNING_PASSPHRASE:-}"
if [ -z "$PASSPHRASE" ]; then
    read -rsp "Passphrase for the key (16 characters or more): " PASSPHRASE; echo
    read -rsp "Repeat: " again; echo
    [ "$PASSPHRASE" = "$again" ] || die "the two are not the same"
fi
[ "${#PASSPHRASE}" -ge 16 ] || die "the passphrase is shorter than 16 characters"

# A keyring of its own, removed at the end: nothing stays in the usual one.
GNUPGHOME="$(mktemp -d)"
export GNUPGHOME
trap 'gpgconf --kill all 2>/dev/null || true; rm -rf "$GNUPGHOME"' EXIT
key() { gpg --batch --quiet --pinentry-mode loopback --passphrase-fd 3 "$@" 3<<< "$PASSPHRASE"; }

key --quick-generate-key "MUTHUR OS packages" ed25519 cert never
FINGERPRINT="$(gpg --batch --with-colons --list-keys | awk -F: '$1 == "fpr" { print $10; exit }')"
key --quick-add-key "$FINGERPRINT" ed25519 sign 3y

umask 077
gpg --batch --armor --export "$FINGERPRINT" > "$OUT/muthur.asc"
key --armor --export-secret-subkeys "$FINGERPRINT" > "$OUT/signing-subkey.asc"
key --armor --export-secret-keys "$FINGERPRINT" > "$OUT/whole-key-backup.asc"
cp "$GNUPGHOME/openpgp-revocs.d/$FINGERPRINT.rev" "$OUT/revoke.asc"

echo
echo "Fingerprint: $FINGERPRINT"
echo "The signing part ends on $(gpg --batch --with-colons --list-keys | awk -F: '$1 == "sub" { print $7; exit }' | xargs -I{} date -d @{} +%Y-%m-%d). Renew it a year before."
echo "Files in $OUT. Only muthur.asc is public."
