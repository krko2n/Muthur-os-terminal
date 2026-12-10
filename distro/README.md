# MUTHUR OS live ISO

Bootable Arch Linux based images that start straight into MUTHUR, with
nothing else to download. Two presets from
[docs/ARCH_DISTRO_PLAN.md](../docs/ARCH_DISTRO_PLAN.md):

| Preset | `--preset` | Boots into | GUI toolkit on the image |
|---|---|---|---|
| Bare Core | `bare-core` (default) | root shell with the MUTHUR banner | none |
| Terminal + Session | `session` | the MUTHUR desktop, fullscreen in cage | WebKit/GTK (bundled) |
| Kiosk | `kiosk` | the session preset, locked down with `packaging/kiosk` | WebKit/GTK (bundled) |

What Bare Core gives you when it boots:

- automatic root login on the screen (tty1) and on the serial console
- the MUTHUR banner with readiness, uptime and memory
- `muthur` CLI: `status`, `doctor`, `config`, `package`, `permissions`, `wiki`
- the offline MUTHUR Manual and survival packs (`muthur wiki search <words>`)
- `nano`, `less`, `htop`, `man`, networking via systemd-networkd

## Build

On Arch Linux, as root, with `archiso` and `grub` installed (`pacman -S archiso grub`):

```bash
# 1. Build the packages (as a normal user)
cd packaging/arch && makepkg -s

# 2. Build the ISO (as root)
sudo distro/build-iso.sh --packages packaging/arch --out distro/out
sudo distro/build-iso.sh --packages packaging/arch --out distro/out --preset session
```

`build-iso.sh` copies the upstream archiso `baseline` profile, applies the
overlay in `distro/profile/` (extra packages, hostname, banner, autologin,
serial console), adds a local pacman repository with the MUTHUR packages, and
runs `mkarchiso`. The ISO and its `.sha256` land in `--out`.

No Arch machine? Run the same steps in a privileged Arch container:

```bash
docker run --rm -it --privileged -v "$PWD":/src archlinux:latest
```

## Test

```bash
distro/test-iso.sh distro/out/muthur-os-*.iso
```

Boots the ISO in QEMU on a serial console and fails unless: the MUTHUR banner
appears, `muthur doctor` passes, the offline manual answers, the desktop app
and WebKit are absent, and unknown commands exit 1. The full console
transcript is saved next to the ISO.

To see the session preset, take a screenshot of the virtual screen once the
desktop is up (several minutes without KVM):

```bash
distro/screenshot-iso.sh distro/out/muthur-os-session-*.iso session.ppm
```

## Install to disk

From any live image, as root:

```bash
muthur-install                  # interactive: pick a disk, user and password
muthur-install --disk /dev/sda --user ripley --password-file pw.txt --yes
```

It erases the chosen disk (you must type its name unless `--yes`), copies the
running live system onto it **offline**, removes the live-media settings
(autologin, archiso boot hooks, the empty root password), creates your user in
`wheel` with sudo, locks root, and installs systemd-boot (UEFI) or syslinux
(BIOS). Session and kiosk installs run MUTHUR as your user instead of root.

Test the whole cycle in QEMU (BIOS path):

```bash
distro/test-install.sh distro/out/muthur-os-*.iso
```

It installs onto a blank virtual disk, boots that disk without the ISO and
fails unless there is a real login prompt, the user can log in, `muthur doctor`
passes, `/` is on the disk, root is locked and the user is in `wheel`.

## Try it in a VM

- **VirtualBox**: new VM, type Linux / Arch Linux (64-bit), 2 GB RAM, attach
  the ISO as the optical drive, boot. EFI and BIOS both work.
- **QEMU**: `qemu-system-x86_64 -enable-kvm -m 2048 -cdrom muthur-os-*.iso`

## Layout

| Path | Purpose |
|---|---|
| `build-iso.sh` | builds the ISO from the baseline profile + overlay |
| `test-iso.sh` | boots it in QEMU and checks the terminal-only promise |
| `screenshot-iso.sh` | boots it with a virtual screen and saves a screenshot |
| `test-install.sh` | installs to a blank virtual disk and boots the result |
| `profile/airootfs/usr/local/bin/muthur-install` | the offline installer on every image |
| `presets/session/` | packages and greetd/cage config for the session preset |
| `profile/packages.x86_64.extra` | packages added to the baseline list |
| `profile/airootfs/` | files copied into the live system |

## Next steps

A guided preset choice inside the installer (today the installed system is the
preset you booted), and UEFI coverage in `test-install.sh`.

The kiosk image has no VT switching, SysRq, power or suspend keys, and no
serial root login. On live media, recovery is simply rebooting.
