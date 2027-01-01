# Updates of MUTHUR OS

An installed system updates Arch Linux and MUTHUR together:

```bash
sudo muthur-update            # update everything
sudo muthur-update --undo     # take the last update back
muthur-update --list          # what can be taken back
```

`sudo pacman -Syu` does the same update, without the note that `--undo` needs.

**State today:** the mechanism is built and tested with throw-away keys. There
is no real signing key and no public repository yet. Until the owner has made
both (see below), an image has no `muthur-keyring` package, and systems
installed from it get updates of Arch only.

## Undo a bad update

Try these in order.

**1. MUTHUR opens, but something is wrong.** In a shell:

```bash
sudo muthur-update --undo
sudo reboot
```

It shows which packages go back to which version, asks, and has pacman install
the old ones. They come from this computer's own store
(`/var/cache/pacman/pkg`), else from MUTHUR's repository, which keeps the last
five versions, or from Arch's archive. Run it again to go back one update more;
the last ten are noted. Packages that an update added stay.

**2. The first screen does not work.** Press Ctrl+Alt+F2, log in, and do the
same. If the screen stays black, choose the text interface while the computer
starts. With UEFI: press `e` in the boot menu, add ` muthur.console=text` at the
end of the line, Enter. With BIOS: at `boot:`, within three seconds, start
typing `muthur muthur.console=text`, Enter.

**3. The computer does not start.** Start the MUTHUR OS live medium (choose it in
the boot menu of the computer, often F12, F9 or Esc right after switching on; by
itself the computer starts its disk again). As root in its shell:

```bash
mount LABEL=MUTHUR /mnt
mount LABEL=MUTHUR_ESP /mnt/boot       # only on UEFI computers
arch-chroot /mnt muthur-update --undo
umount -R /mnt
reboot
```

This needs no network when the old packages are in the computer's own store:
everything an update ever installed, and MUTHUR's packages as they came with the
installation, if the image was built from signed ones. Packages of Arch as they
came with the installation have to be downloaded, so the first undo after
installing usually needs a network (see "Join a Wi-Fi network" in
[distro/README.md](../distro/README.md)). If one old package cannot be had
anywhere, nothing is changed.

Afterwards, wait with the next `muthur-update` until the problem is fixed: it
installs the newer versions again. Do not empty `/var/cache/pacman/pkg` before
you know that an update is good.

Not covered: your own files and settings are not touched by an update or by
going back, and an update that changed the format of a program's data does not
change it back. Snapshots of the whole disk are not built.

## How a package is trusted

- Every package of MUTHUR and the list of them carry a signature, and only a
  key that the computer trusts is accepted (`SigLevel = Required TrustedOnly` in
  `/etc/pacman.d/muthur-repo.conf`). MUTHUR's comes in the package
  `muthur-keyring`.
- The keys come with the installation medium, so the first update is checked as
  well. That makes the medium the thing to verify: compare its SHA-256.
- A package or list that is unsigned, changed, or signed by anybody else is
  refused, and nothing is changed. `distro/test-updates.sh` proves each case
  with the real pacman; `distro/test-install.sh` does it on an installed system.
- `--undo` takes nothing without a signature either, not even from the
  computer's own store, and checks that what came is the version it asked for.
- pacman may offer to fetch an unknown key from the internet. A key fetched that
  way is still not trusted.
- MUTHUR's repository is the last one in `/etc/pacman.conf`, so it cannot
  replace a package that Arch has under the same name.

What this does not protect against:

- **Whoever has the signing key** can install anything on every system: that is
  why the key has its own rules below.
- **An old list.** A server that is taken over can keep showing yesterday's
  signed list and so hold back updates. An update never goes back to an older
  version. pacman has no expiry date for lists.
- **pacman trusts keys for everything it installs.** A signature of MUTHUR's
  key would also be accepted on a package from an Arch mirror, and one of an
  Arch packager, or of a key you added yourself, on a package of MUTHUR. The
  same is true of every other repository somebody adds to Arch.

If MUTHUR's server is down or refused, `muthur-update` stops before anything is
installed. Arch alone can still be updated: put a `#` before the `Include` line
of `muthur-repo.conf` in `/etc/pacman.conf` until it is back.

## For the owner: the first time

Nothing here has been done yet, and only the owner does it.

1. **Make the key** on your own computer, in a new folder outside the
   repository. On Windows use "Git Bash":

   ```bash
   packaging/arch/new-signing-key.sh ~/muthur-key
   ```

   | File | What to do with it |
   |---|---|
   | `muthur.asc` | public: add it to `packaging/arch/muthur-keyring/keys/` |
   | `signing-subkey.asc` | secret: goes to GitHub in step 2, then delete it |
   | `whole-key-backup.asc`, `revoke.asc` | secret: on two USB sticks that are kept in different places, nowhere else |

   Keep the passphrase in a password manager, not beside the files.

2. **Give GitHub the signing part.** In the repository under Settings,
   Environments, make one named `package-signing`. Set yourself as required
   reviewer and allow only the branch `main`. Add two secrets to it:
   `MUTHUR_SIGNING_KEY` (the contents of `signing-subkey.asc`) and
   `MUTHUR_SIGNING_PASSPHRASE`.

3. **Merge the public key** in a pull request.

4. **Publish:** Actions, "Packages - Sign and Publish", Run workflow, on `main`.
   It builds the packages, waits for your approval, signs them and puts them
   into the release named `packages`. From then on they are public. If the
   upload breaks off, run the failed job again at once: it repairs the rest, and
   until then systems may be unable to update.

5. **Build the ISO from the published packages,** not from new ones: download the
   `.pkg.tar.zst` and `.sig` files of that release into one folder and give it to
   `distro/build-iso.sh --packages`. Then a new system can go back to exactly
   what it was installed with.

Later updates are step 4 alone. The other way is by hand on an Arch Linux
machine: `packaging/arch/make-repo.sh --help`.

**A bad version went out:** do not remove or replace files. Fix or revert the
change on `main` and publish again: the new build has a higher number, so every
system gets it with its next update.

## For the owner: changing keys

- **The signing part ends after three years.** Renew it a year before with
  `whole-key-backup.asc` (`gpg --quick-set-expire <fingerprint> 3y '*'`), export
  `muthur.asc` again into `keys/`, raise `pkgver` in `packaging/arch/muthur-keyring/PKGBUILD`,
  and publish. Systems that did not update in that year refuse everything
  afterwards, and need the new `muthur-keyring` by hand:
  `sudo pacman -U <file>`.
- **A new key:** add its public file to `keys/`, raise `pkgver` and publish that
  with the old key. Some months later put the new key into the two secrets and
  give the workflow the fingerprint of the old one (`old_key`), once: everything
  that is published is then signed anew.
- **The signing key was stolen:** stop publishing, delete both secrets on
  GitHub, and make a new key. Write the fingerprint of the old one into
  `keys/revoked`, remove its `.asc`, raise `pkgver`, delete the release
  `packages` (the one case where that is right: nothing in it can be trusted any
  more), publish anew, and tell users to install
  the new `muthur-keyring` by hand, with its SHA-256 from a place the thief does
  not control: a file signed with the stolen key proves nothing.
