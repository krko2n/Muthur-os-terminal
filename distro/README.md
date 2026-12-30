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
- `nano`, `less`, `htop`, `man`
- wired networking by itself, Wi-Fi with `iwctl` (below), and hardware
  firmware and CPU microcode (every preset has these)
- no SSH server running and no cloud-init

## Join a Wi-Fi network

From the terminal, as root (on an installed system put `sudo` in front):

```bash
iwctl device list                                # the card, usually wlan0
iwctl station wlan0 scan
iwctl station wlan0 get-networks
iwctl station wlan0 connect "Network name"       # asks for the password
ping -c 3 archlinux.org
```

A hidden network: `iwctl station wlan0 connect-hidden "Network name"`. The
network is remembered, and `muthur-install` takes it along to the installed
system. If `device list` shows nothing, `rfkill list` tells whether a switch or
key has turned the radio off (`rfkill unblock wlan`).

## SSH

SSH is installed but switched off, on the live system and after installing.
To let others log in to an installed system: `sudo systemctl enable --now sshd`.
On live media root has no password, and SSH refuses empty passwords.

## Updates

An installed system has Arch's mirrors set up and its own package signing keys,
made during the installation, so `sudo pacman -Syu` updates all of Arch. MUTHUR's
own packages are not updated yet: there is no MUTHUR package server so far.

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
and WebKit are absent, unknown commands exit 1, SSH and cloud-init are off, the
firmware is there, and `iwctl` joins a network between two simulated Wi-Fi
radios. That shows the software works, not that any real Wi-Fi card does. The
full console transcript is saved next to the ISO.

To see the session preset, take a screenshot of the virtual screen once the
desktop is up (several minutes without KVM):

```bash
distro/screenshot-iso.sh distro/out/muthur-os-session-*.iso session.ppm
```

## Install to disk

From any live image, as root:

```bash
muthur-install                  # interactive: pick an edition, disk, user and password
muthur-install --edition terminal --disk /dev/sda --user ripley --password-file pw.txt --yes
```

On the session and kiosk images, type it into MUTHUR's own terminal.

| Edition | `--edition` | What ends up on the disk | Install it from |
|---|---|---|---|
| Terminal only | `terminal` | text only: the desktop, WebKit and GTK are removed | any image |
| Desktop | `desktop` | MUTHUR starts fullscreen | session or kiosk image |
| Kiosk | `kiosk` | the desktop with the `packaging/kiosk` lockdown | session or kiosk image |

Enter, or leaving `--edition` out with `--yes`, installs the edition you booted.
The Bare Core image has no desktop on it and installs without a network, so it
can only install the terminal edition. It says so before it touches the disk.

It erases the chosen disk (you must type its name unless `--yes`), copies the
running live system onto it **offline**, removes the live-media settings
(autologin, archiso boot hooks, the empty root password, SSH if you had started
it), creates the package signing keys, creates your user in `wheel` with sudo,
locks root, and installs systemd-boot (UEFI) or syslinux (BIOS). The desktop and
kiosk editions run MUTHUR as your user instead of root.

Test the whole cycle in QEMU (BIOS unless `FIRMWARE=uefi`):

```bash
distro/test-install.sh distro/out/muthur-os-2*.iso
FIRMWARE=uefi distro/test-install.sh distro/out/muthur-os-2*.iso
EDITION=kiosk distro/test-install.sh distro/out/muthur-os-session-*.iso
```

It installs onto a blank virtual disk, boots that disk without the ISO and
fails unless there is a real login prompt, the user can log in, `muthur doctor`
passes, `/` is on the disk, root is locked and the user is in `wheel`. It also
checks the edition: no graphical packages on `terminal`, MUTHUR running as the
new user on `desktop` and `kiosk`, and the power key and SysRq off only on
`kiosk`. SSH and cloud-init must be off. Then it runs `pacman -Syu`, installs a
package, reinstalls the kernel and boots once more, so it needs a network.
GitHub runs it on every change to `distro/`, for BIOS and UEFI.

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

Choosing the time zone, language and keyboard during the installation, and a
prebuilt package repository, so an installed system can update MUTHUR. Nothing
has been tried on a physical computer yet. Secure Boot has to be off.

The kiosk image has no VT switching, SysRq, power or suspend keys, and no
serial root login. On live media, recovery is simply rebooting.
