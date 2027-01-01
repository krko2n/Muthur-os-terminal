# Changelog

All notable changes to MUTHUR OS Terminal will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

For detailed commit history, see [VERSION_HISTORY.md](VERSION_HISTORY.md).

## [Unreleased]

### Added
- Live ISO: hardware firmware, CPU microcode and Wi-Fi (`iwctl`), so it can get online on real computers.
- The text-only live ISO, and systems installed from it, open the text interface on the first screen: in kmscon, or on the plain console when kmscon cannot be used. A second screen keeps the plain login.
- `muthur` as one native program for the terminal commands, installed by `./install.sh` and `make install`. It gives the same answers and exit codes as before and needs no Node.js, so `muthur doctor` no longer checks for it and `muthur status` no longer shows its version. The Arch and Debian packages ship it too.

- `muthur shell`: MUTHUR as a full-screen text interface, with real shells in tabs and split panes and live system and network panels. It needs no desktop and runs on the Linux console (16 colours, console font), in kmscon and in any terminal. Ctrl+Space opens its commands. See `docs/TEXT_INTERFACE.md`.
- `muthur shell` is laid out like the desktop edition: the system panel with a large clock, hardware and a memory field at the left, the network and the assistant at the right, the file manager below. New in it: the assistant (`# goal`, `wiki`, `web`, `fetch`, questions to the local AI), the file manager that follows the shell and opens files in your editor, web tabs that show pages as text, all 19 themes with a live picker (`--theme`, saved in `interface.toml`), the start sequence (`--no-boot` skips it), a power menu with a countdown, and alerts when processor, memory or a disk runs full.
- MUTHUR's light GUI, `muthur-kms`: the interface of `muthur shell` drawn as pixels straight to the screen through the kernel (DRM/KMS), without X, Wayland or a browser. It has the desktop edition's globe with earthquakes and the space station, smooth charts, the memory field, file icons, the keyboard on the screen in 14 layouts, the settings, the command palette (F1), the desktop's shortcuts, a mouse (tabs, panes, wheel, selecting, dragging borders), five typefaces, terminal profiles, layout presets, loadouts, glow and scan lines. It reads the keyboard and the mouse itself, swaps buffers in step with the screen and uses every connected screen. Not in it: sounds, the three games, the offline map viewer and pictures in web pages. It has only been run in virtual machines. See `docs/OWN_RENDERER.md`.
- The text-only live ISO starts the light GUI on the first screen where it can draw, and the text interface where it cannot. `muthur.console=text` on the kernel command line, or `text` in `/etc/muthur/console`, starts the text interface on purpose.
- `muthur shell`: the open tabs come back at the next start, the settings and the start presets (BIOS, CRT, silent) are reachable from the commands (Ctrl+Space, `K`).

- Installed systems can update MUTHUR itself from a signed package repository: `sudo muthur-update`. Unsigned, changed and foreign packages are refused. `sudo muthur-update --undo` takes the last update back, also from the live medium when the computer does not start. There is no signing key and no public repository yet. See `docs/UPDATES.md`.
- `muthur-install` asks for the keyboard layout, time zone, language and computer name, shows every disk with what is on it, and sums everything up before it erases anything. It refuses a disk that is in use.
- The mouse works in the light GUI for ordinary users on installed systems, without a right to read the keyboard.

### Changed
- What runs on the first screen is a package of its own, `muthur-console-git`, so that updates reach it.
- The user that `muthur-install` creates is no longer in the group `input`, which let every program of that user read all keyboards.
- The backend moved out of the desktop app into a library (`crates/muthur-core`) that both editions use and that contains nothing graphical.

### Fixed
- Live ISO and installed systems: SSH no longer runs and cloud-init is gone. Before, an installed computer accepted password logins over the network.
- Installed systems can run a full Arch update: `muthur-install` creates the package signing keys, the image has Arch's mirrors, and a kernel update rebuilds the right initramfs.
- `make install` left out the terminal commands and put the app in their place. It now runs the normal installer, without changing what starts at boot.
- `make test` and `make version` called scripts that did not exist.

### Planned
- Prebuilt Arch package

---

## [0.2.0] - 2026-12-24

The first release with ready-made packages. MUTHUR now remembers your tabs, splits the terminal,
shows live data on the globe, and can be installed as a live system. Many things
that only looked finished in 0.1.1 now work, first of all the terminal itself.

### Added
- Split panes: `Ctrl+Shift+D` splits the shell to the right and `Ctrl+Shift+S` downwards, `Ctrl+Shift+Arrows` move between the panes, and the line between them can be dragged. Splits come back after a restart.
- Debian and Ubuntu package with everything the installer sets up, and an AppImage that needs no installation.
- Tabs come back after a restart: shells in their folders, web pages when you look at them, in the same order. Programs are not started again. Can be turned off under Settings > System.
- Copy and paste in the terminal (`Ctrl+Shift+C`, `Ctrl+Shift+V`), true-color support, and one list of all shortcuts in Settings.
- Globe with live data: earthquakes of the last 24 hours (USGS) and the position of the space station. It replaces a feed that had started to require an account; since then the globe had shown five invented events.
- Offline map in Settings: the world outline always works, installed MBTiles maps are drawn on top.
- Survival pack 1.0: 37 sourced field notes on water, food, first aid, shelter, power, radio, navigation and hazards, instead of placeholders.
- Power menu: shut down, restart or leave MUTHUR, with a countdown. Before, the screen only played an animation.
- On-screen keyboard: working Ctrl, Alt and AltGr, arrow keys, and the AltGr characters of each layout.
- Command palette: arrow keys, games, loadouts and new tabs.
- File manager: hidden files on request, and the reason when a folder may not be opened.
- Terminal commands: `muthur doctor`, `muthur config validate`, `muthur package list|inspect|validate`, `muthur permissions list|check`, `muthur wiki search|open`, plus the old names `info`, `sysinfo`, `conf`, `settings`, `perms`, `pkg`, `check`. `muthur status` now reports real readiness from the doctor checks.
- MUTHUR Manual content pack: offline help about MUTHUR itself, searchable with `muthur wiki`.
- MUTHUR OS live ISOs: Bare Core (terminal-only), Terminal + Session (boots into the desktop) and Kiosk (locked down). `distro/build-iso.sh --preset ...` builds them from the archiso baseline profile; `distro/test-iso.sh` boots them in QEMU and checks the terminal-only promise or the kiosk lockdown.
- `muthur-install`: offline installer on every MUTHUR OS image. From the session and kiosk images you choose the edition: terminal only, desktop or kiosk (`--edition` answers in advance). Copies the live system to a disk, removes live-media settings, creates a sudo user, locks root, installs systemd-boot (UEFI) or syslinux (BIOS). `distro/test-install.sh` installs onto a blank virtual disk and boots the result.
- Arch packaging split into `muthur-cli-git` (Node only) and `muthur-os-terminal-git` (desktop), so a terminal-only system never installs WebKit/GTK.
- The installer installs content packs; `scripts/uninstall.sh --prefix` removes custom-prefix installs.
- GREEN TERMINAL (green on pure black) and GREY OPS (grey chrome with green/orange/red status) themes.
- Status colours in every theme: CPU, RAM, disk, per-process CPU and network state turn orange when worth a look and red when dangerous; an alarm sounds once when a reading enters the red.
- Installer boots straight into MUTHUR by default: autostart after a desktop login, or a greetd autologin session (cage) on machines without a graphical login. `--no-boot` opts out.
- eDEX-style kernel boot log with [ OK ]/[ WARN ] tags, staggered panel sounds and a terminal output tick.

### Changed
- Settings: named tabs instead of F1 to F6, readable text on small screens, and a preview for every layout. The plugin slots, which switched nothing, are gone.
- One set of games instead of two copies. High scores are saved wherever a game is opened, games keep running in background tabs, and the keys shown on the buttons work.
- The cursor follows the theme colour, and its tip is where the click lands.
- Without a GPU (virtual machines) MUTHUR turns off glow and motion by itself. Machines with a GPU now use it in Wayland sessions too, including the MUTHUR boot session, and Microsoft Surface devices are no longer taken for virtual machines. `MUTHUR_SAFE_RENDER=1` forces the old behaviour.
- Removed unused dependencies: `@react-three/drei`, both shell plugins, `thiserror` and `libc`.
- First-boot setup opens as a SETTINGS tab inside the main window instead of a floating dialog; choices apply live.
- On-screen keyboard matches eDEX-UI: flat keys, solid fill while pressed, a blink on release, outlined space bar and a seamless L-shaped Enter.
- The boot screen follows the selected theme instead of a fixed dark blue.
- README rewritten: screenshots, a three-command quick start, start-at-boot and theme status-colour tables, the terminal-only CLI, current tab and globe names, and troubleshooting for blank windows and the boot session. Outdated labels and the manual uninstall list were replaced with `make uninstall`.

### Fixed
- Starting MUTHUR at boot did not work on Debian and Ubuntu: it fought with the text login over the same screen, the login shown after MUTHUR ends was not found, and on Debian the installer overlooked greetd and did not install Xwayland, which fullscreen needs there. Run `./install.sh` once to repair an existing installation.
- `make update` replaced only the app. The terminal commands, offline notes, boot session and `kys` stayed at the old version, and `muthur status` opened a window. It now installs everything, keeps commits of your own on a branch instead of dropping them, and brings back local changes when it fails too.
- `muthur` did not start from a text console on Arch, Debian and Ubuntu: it needed a `seat` group or an `sg` command that is not there.
- A failed `seatd` service on Arch since systemd 263. MUTHUR gets its screen from systemd-logind and no longer installs or starts `seatd`; an update switches it off when it fails and nothing else needs it.
- Uninstalling no longer leaves the machine booting into MUTHUR commands that are gone: `scripts/uninstall.sh` removes the autostart entry, brings back a greeter you had before, and otherwise switches greetd off so the normal text login returns.
- The terminal had no colours and no visible cursor in installed builds: the security policy blocked the styles it needs.
- Typing lagged by seconds in virtual machines. 56 characters took 11 seconds to arrive, now under one.
- `kys` failed on every systemd distribution: it called `loginctl poweroff`, which does not exist there.
- Box drawing, accents and other multi-byte characters were garbled in larger output.
- Shells in background tabs were squeezed to 8 columns, which scrambled whatever ran in them.
- `F1` and `Ctrl+Tab` did nothing while the terminal had the focus, and after setup or a tab change typing went nowhere until you clicked.
- `Ctrl+Shift+Tab` did nothing in the desktop app: Linux reports Shift+Tab as a key of its own.
- Letters typed on the first setup screen went into the hidden shell behind it.
- Leaving a fullscreen game wiped every open shell.
- `exit` left a dead tab and a zombie process. The tab now closes, and the last shell is replaced by a new one.
- The first prompt could get lost when the shell started faster than the window.
- The file manager follows `cd` in every shell, not only bash, and no longer types `cd` into a program that is running.
- Web tabs sent a request for every typed letter and shared one page between all tabs. Links in lists, tables and paragraphs, such as search results, could not be clicked, and text after the first script on a page was dropped.
- Network speed was three times too high, and traffic through containers and bridges was counted twice.
- Disks were listed once per btrfs subvolume, and a volume without a size crashed the system panel.
- 12 of the 13 national keyboard layouts had broken or misplaced characters. The chosen layout and the web bookmarks were forgotten at every start.
- The offline pack recorded modules as installed that were never downloaded, and an update could run the Ollama installer without asking.
- MUTHUR did not start on a system without a certificate list, although it needs no network.
- A crash outside a panel left a black screen; it now offers a restart.
- The first-boot setup did not mark the selected theme, and its name was unreadable while the pointer was on it.
- Commands the GUI types into the terminal can no longer carry a line break or control character, so they always wait for your Enter. The AI risk warning no longer promises a confirmation step that does not exist: MUTHUR never runs AI suggestions.
- `scripts/uninstall.sh` without `--prefix` now uses the prefix `install.sh` recorded in `~/.config/muthur/install-prefix`, and a default `/usr/local` uninstall also removes `/usr/bin/muthur-session` and the Wayland session entry.
- WebKit aborted on the first sound (blank window) because the installer and PKGBUILD did not pull in gst-plugins-base/good (autoaudiosink).
- BIOS BLUE status red was unreadable on its blue background (2.4:1 contrast).
- `./install.sh --no-deps` failed with "cargo: command not found" in non-interactive shells because ~/.cargo/env was only loaded by the skipped Rust step.
- The SETTINGS tab could show the shell instead of its content: React reused the node the terminal is attached to.
- The fullscreen boot session (greetd + cage) exited immediately on virtual machines and machines without a GPU render node ("Unable to create the wlroots renderer"); it now falls back to software rendering like the launcher, and logs to ~/.local/state/muthur/session.log instead of the runtime directory that is wiped on logout.
- The interactive installer enabled greetd even when another display manager (LightDM, GDM, SDDM) already owned the screen.

---

## [0.1.1] - 2026-05-24

### Fixed
- Fixed Arch Linux package name: webkit2gtk -> webkit2gtk-4.1
- Fixed CI/CD workflow to handle missing package-lock.json
- Added --legacy-peer-deps to npm install
- Made clippy and fmt checks non-blocking

### Changed
- Redesigned README with focus on install/upgrade/uninstall
- Updated all documentation with correct Arch package names

### Added
- Version bump script (version-bump.sh)
- Automatic changelog generator (generate-changelog.sh)
- GitHub Actions workflow for version history updates
- QUICK_REFERENCE.md for common commands

---

## [0.1.0] - 2026-05-24

### Added
- Initial release of MUTHUR OS Terminal
- Multi-tab terminal emulator with xterm.js
- Real-time system monitoring (CPU, RAM, processes, network)
- AI assistant integration via Ollama
  - Command suggestions with `#` prefix
  - Auto-execute capability
  - Error debugging assistance
- File system explorer with full filesystem access
- 3D WebGL globe visualization for network status
- Sci-fi CRT aesthetic with:
  - Custom cursor
  - Scanline effects
  - Matrix green color scheme
  - Glow effects
- Automatic crash reporting to `~/.config/xKOR_3RR0R/crash_reports/`
- PTY session management with batched output (16ms frames)
- Cross-platform Linux support (Arch, Ubuntu, Debian, Fedora)
- One-command installation script
- AppImage and Deb package generation

### Technical Details
- Tauri 2.0 for native window management
- Rust backend with portable-pty
- React 19 with TypeScript
- TailwindCSS for styling
- Three.js for 3D graphics
- Optimized for <10% idle CPU usage

### Known Issues
- Windows/macOS support not yet implemented
- Browser panel placeholder (not functional)
- AI auto-execute has no confirmation dialog (resolved: suggestions are never executed; queued commands are typed without Enter for you to review)
- No session persistence between restarts

---

## Version History

- **v0.1.0** (2026-05-24) - Initial release

---

## Migration Guides

### From eDEX-UI

MUTHUR is inspired by eDEX-UI but is not a drop-in replacement. Key differences:

**Architecture**:
- eDEX-UI: Electron
- MUTHUR: Tauri (lighter, faster)

**Terminal**:
- Both use xterm.js
- MUTHUR adds multi-tab support
- MUTHUR has AI command suggestions

**System Monitor**:
- Similar functionality
- MUTHUR updates every 2s (configurable)
- Lighter resource usage

**Migration Steps**:
1. Install MUTHUR alongside eDEX-UI (no conflicts)
2. Test your workflows
3. Customize MUTHUR to match your preferences
4. Uninstall eDEX-UI when satisfied

---

## Contributing

See [DEVELOPMENT.md](DEVELOPMENT.md) for development guidelines.

---

## Links

- **Repository**: https://github.com/krko2n/Muthur-os-terminal
- **Issues**: https://github.com/krko2n/Muthur-os-terminal/issues
- **Releases**: https://github.com/krko2n/Muthur-os-terminal/releases
