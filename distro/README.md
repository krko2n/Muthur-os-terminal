# MUTHUR OS live ISO

A bootable Arch Linux based image that starts straight into MUTHUR's
terminal-only core: no display server, no GUI toolkit, nothing to download.
This is the **Bare Core** preset from [docs/ARCH_DISTRO_PLAN.md](../docs/ARCH_DISTRO_PLAN.md).

What you get when it boots:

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

## Try it in a VM

- **VirtualBox**: new VM, type Linux / Arch Linux (64-bit), 2 GB RAM, attach
  the ISO as the optical drive, boot. EFI and BIOS both work.
- **QEMU**: `qemu-system-x86_64 -enable-kvm -m 2048 -cdrom muthur-os-*.iso`

## Layout

| Path | Purpose |
|---|---|
| `build-iso.sh` | builds the ISO from the baseline profile + overlay |
| `test-iso.sh` | boots it in QEMU and checks the terminal-only promise |
| `profile/packages.x86_64.extra` | packages added to the baseline list |
| `profile/airootfs/` | files copied into the live system |

## Next presets

The Terminal + Session preset (cage + greetd + the desktop app) reuses this
script with `muthur-os-terminal-git` added; see the roadmap.
