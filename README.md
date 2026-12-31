<div align="center">

<br>

<img src="banner.png" alt="MUTHUR OS Terminal" width="100%">

<br>

```
 SYSTEM ONLINE ──────────────────────────────────────────────────────────
 PLATFORM: Linux (Arch | Ubuntu | Debian | Fedora)    BINARY: ~18 MB
 BACKEND:  Rust + Tauri v2                            CPU:    <10% idle
 FRONTEND: React 19 + TypeScript + Vite               RAM:    ~150 MB
 AI:       Ollama (llama3.2 default, optional)        STATUS: ACTIVE
 ────────────────────────────────────────────────────────────────────────
```

<p align="center">
  <img src="https://img.shields.io/badge/MIT-License-00ff41?style=flat-square&labelColor=0d1117" alt="MIT">
  <img src="https://img.shields.io/badge/Linux-Only-FFC131?style=flat-square&logo=linux&logoColor=white&labelColor=0d1117" alt="Linux">
  <img src="https://img.shields.io/badge/Tauri-v2-00d4ff?style=flat-square&logo=tauri&logoColor=white&labelColor=0d1117" alt="Tauri">
  <img src="https://img.shields.io/badge/Rust-Backend-e44d26?style=flat-square&logo=rust&logoColor=white&labelColor=0d1117" alt="Rust">
  <img src="https://img.shields.io/badge/React-19-61dafb?style=flat-square&logo=react&logoColor=white&labelColor=0d1117" alt="React">
  <img src="https://img.shields.io/badge/Ollama-AI-a855f7?style=flat-square&labelColor=0d1117" alt="Ollama">
  <img src="https://img.shields.io/github/actions/workflow/status/krko2n/Muthur-os-terminal/ci.yml?branch=main&style=flat-square&labelColor=0d1117&label=CI" alt="CI">
  <img src="https://img.shields.io/github/stars/krko2n/Muthur-os-terminal?style=flat-square&labelColor=0d1117&color=f5a623" alt="Stars">
</p>

**A fullscreen sci-fi terminal for Linux that can replace your desktop.**<br>
*Inspired by eDEX-UI and MU/TH/UR 6000 from Alien (1979).*

<br>

[`> QUICK START`](#quick-start) · [`> FEATURES`](#features) · [`> USAGE`](#usage) · [`> THEMES`](#themes) · [`> TROUBLESHOOTING`](#troubleshooting) · [`> LIVE`](https://krko2n.github.io/Muthur-os-terminal)

</div>

---

<p align="center">
  <img src="docs/screenshots/dashboard-grey-ops.png" alt="MUTHUR dashboard in the GREY OPS theme: clock, hardware, CPU, memory grid, storage and processes on the left, a terminal with the output of muthur doctor and a wiki search in the centre, a globe with earthquakes, network and AI on the right, file manager and on-screen keyboard at the bottom" width="100%">
  <br>
  <sub>GREY OPS theme. Only status colours stand out: the disk and the busiest process are orange. Taken in a virtual machine without a graphics card, which is why the CPU is busy.</sub>
</p>

## What is MUTHUR?

MUTHUR is a real Linux terminal wrapped in a science-fiction cockpit: live system panels, a rotating globe, a local AI assistant, a file manager and an on-screen keyboard around a full shell. It is a native app built with Tauri v2 and Rust, not a theme for another terminal.

It can run in a window, fullscreen on your desktop, or as the whole desktop: the installer can make the computer boot straight into MUTHUR.

It is a spiritual successor to [eDEX-UI](https://github.com/GitSquared/edex-ui), rebuilt with a lighter stack:

| | eDEX-UI | MUTHUR |
|---|---|---|
| Framework | Electron | Tauri v2 (Rust) |
| Binary size | ~200 MB | ~18 MB |
| Idle CPU | 20-40% | <10% |
| RAM | 400+ MB | ~150 MB |
| AI | None | Local Ollama, optional |
| Terminal tabs | No | Yes |
| Boots as the desktop | No | Yes (greetd + cage) |
| Status | Archived | Active |

---

## Quick start

On a Linux machine with `git`:

```bash
git clone https://github.com/krko2n/Muthur-os-terminal.git
cd Muthur-os-terminal
./install.sh
```

Then run `muthur`, or find **MUTHUR OS Terminal** in your app menu. Next time you start the computer, MUTHUR opens by itself (see [Starting at boot](#starting-at-boot)).

On first launch a **SETTINGS** tab opens next to the shell. Pick a colour scheme, typeface, layout, boot style and sound pack; every choice applies live. Press **Ctrl+S** or **SAVE AND ENTER** to save and switch to the shell.

<p align="center">
  <img src="docs/screenshots/setup-tab.png" alt="First-boot setup tab with sections for colour scheme, typeface, panel layout, boot sequence and sound" width="100%">
  <br>
  <sub>First-boot setup, shown as a tab inside the main window.</sub>
</p>

---

## Features

- **Terminal** - full Linux shell with tabs, split panes, true colour, copy and paste, and Unicode
- **First-boot setup tab** - configure the look and sound in a tab, with live preview
- **Themes with status colours** - 19 colour schemes plus a custom editor; in every one, green means OK, orange means worth a look, red means danger
- **System monitor** - CPU graph, memory grid, storage, processes and network, each coloured by load
- **Sound** - keyboard clicks, panel sounds during start-up, a quiet tick on terminal output, and a single alarm when something goes red; nine sound packs
- **On-screen keyboard** - eDEX-style keys that light up as you type
- **AI assistant** - local Ollama chat that checks your offline archive first; network use only through explicit `web` and `fetch` commands
- **Globe** - live earthquakes (USGS) and the International Space Station; a plain map when offline
- **File manager** - browse your files and open them in an editor tab
- **Text browser** - built-in http/https browser with per-tab history and images drawn as ASCII art
- **Settings tab** - style, layout, system, offline packs, games, and notes with the key list
- **Command palette** - F1 to find any action, theme or game
- **Boots as the desktop** - optional fullscreen session with no other desktop needed
- **Terminal-only CLI** - `muthur doctor`, `status`, `wiki`, `package` and more, without starting the GUI
- **Live ISO** - build a bootable MUTHUR OS image from [`distro/`](distro/README.md)

---

## Requirements

Linux only. Windows and macOS are not supported.

| | Minimum | Recommended |
|---|---|---|
| Distribution | Arch, Ubuntu 22.04+, Debian 12+, Fedora 38+ | Arch or Ubuntu 24.04 |
| CPU | 64-bit Intel or AMD (x86_64) | |
| RAM | 2 GB | |
| Disk | 500 MB free | |
| Graphics | OpenGL 3.0 (most GPUs from 2010 on); virtual machines use software rendering | |
| Screen | 1280x720 | 1920x1080 fullscreen |
| Optional | | [Ollama](https://ollama.com/) for the AI panel |

You do not need a desktop environment. On a machine without one, the installer sets up everything MUTHUR needs to run on its own.

---

## Installation

`./install.sh` does the whole job:

1. Detects your distribution (Arch, Ubuntu, Debian or Fedora)
2. Installs the system libraries, including WebKitGTK, GStreamer audio and fonts
3. Installs Rust and Node.js if they are missing
4. Installs Ollama for the AI panel (optional; the install continues if it fails)
5. Builds MUTHUR from source (5-10 minutes)
6. Installs `muthur`, `muthur-cli`, `muthur-ui`, `muthur-offline-pack` and `kys` into `/usr/local/bin`, and the content packs into `/usr/local/share/muthur/packs`
7. Adds MUTHUR to your app menu
8. Sets MUTHUR to start at boot

It asks for your sudo password only when it needs to install system files, and it lists those changes before making them.

### Installer options

| Option | What it does |
|---|---|
| `--dry-run` | Shows what it would do, then exits without changing anything |
| `--no-deps` | Skips installing distribution packages, Rust and Node.js |
| `--no-ollama` | Leaves out the optional offline AI setup |
| `--no-boot` | Leaves start-up unchanged |
| `--prefix "$HOME/.local"` | Installs commands under that prefix and skips system session files |
| `--quiet` | Prints less, for scripted runs |

**Running as root:** blocked on normal systems to avoid files owned by root in your home folder. It is allowed automatically on the Arch ISO, in containers, in virtual machines and on CI runners. Set `MUTHUR_ALLOW_ROOT=1` to force it elsewhere.

### Starting at boot

Unless you pass `--no-boot`, the installer makes MUTHUR the first thing you see:

| Your machine has | What the installer does |
|---|---|
| A desktop login screen (LightDM, GDM, SDDM) | Adds an autostart entry, so MUTHUR opens fullscreen right after you log in |
| No graphical login | Installs greetd, cage, WebKit, audio and fonts, and logs you straight into a fullscreen MUTHUR session |

Any existing `/etc/greetd/config.toml` is backed up first. To undo the boot setup, run `muthur-ui disable`; to turn it back on, `muthur-ui enable`.

---

## Usage

### Keyboard shortcuts

| Keys | Action |
|---|---|
| `Ctrl+Shift+T` | New terminal tab |
| `Ctrl+Shift+W` | Close the current pane, or the tab when it is not split |
| `Ctrl+Shift+D` / `Ctrl+Shift+S` | Split the shell to the right / downwards |
| `Ctrl+Shift+Arrows` | Move between split panes |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Next / previous tab |
| `F1` | Command palette: find any action, theme or game |
| `Esc` | Close the command palette |
| `Ctrl+Shift+C` / `Ctrl+Shift+V` | Copy / paste in the terminal |
| `Ctrl+Shift+L` | File manager as list or grid |
| `Ctrl+Shift+P` | Hide your typing on the keyboard panel |
| `Ctrl+S` | Save and close the first-boot setup |

### Tabs

The buttons above the terminal open new tabs:

- **+ SHELL** - another terminal
- **+ WEB** - the built-in text browser
- **+ SETTINGS** - the settings deck

Click a tab to switch to it, or its **x** to close it.

The two small buttons next to them split the shell, to the right or downwards. The new shell opens in the same folder. Click a pane to type there, drag the line between panes to resize them, or double-click it to make them equal. A tab holds up to eight shells, as long as they stay big enough to read.

After a restart your shells and web tabs come back: each shell as a new one in the same folder and the same split, each web page when you look at its tab. Programs, editors and games are not started again. Only folders and web addresses are stored, on this computer; output and commands are not. To turn it off and delete the list, open **+ SETTINGS > SYSTEM > REOPEN TABS AT START**. If MUTHUR fails to start twice in a row, it opens one plain shell instead.

### Panels

| Panel | What it shows |
|---|---|
| Top bar | CPU, RAM, uptime and power |
| Left | Clock, hardware, CPU graph, memory grid, storage and top processes |
| Right | Globe (QUAKES, STATION), network and the AI assistant |
| Bottom | File manager and on-screen keyboard |

### Built-in browser

Open a **+ WEB** tab, type a URL or search term and press Enter. Pages are shown as styled text with clickable links, and images as ASCII art. Every tab keeps its own history. Unsafe schemes (`file://`, `javascript:`, `data:`, `ftp://`) are refused.

### AI assistant

Type a question in the right-hand panel:

```
What does the chmod command do?
How do I find large files on my system?
```

The assistant uses your Ollama server (local by default) and searches the offline archive first when one is installed. Long replies can be stopped. Suggested commands are shown for you to review, never run automatically, with extra warnings for destructive ones. Only `web <query>` and `fetch <url>` reach the internet.

### Offline knowledge

Survival field notes and the MUTHUR manual are built in: type `wiki water` in the AI panel, or `muthur wiki search water` in a shell.

For more, open **+ SETTINGS**, then **OFFLINE**, and choose a local AI model, a Wikipedia archive (ZIM) or a map (MBTiles), then press INSTALL. That types the command into your shell; nothing downloads until you press Enter and answer its questions. The map next to it works without any download.

### Globe

The globe shows earthquakes of magnitude 4.5 and up from the last 24 hours (data: USGS). **STATION** follows the International Space Station (data: wheretheiss.at, contacted only while that view is open). Without a network it stays a plain map.

### Terminal-only CLI

Every `muthur <command>` works on a plain text console or over SSH, with no GUI, AI or network:

```bash
muthur doctor                              # check this machine (exit 1 if not ready)
muthur status                              # host, memory, uptime, readiness
muthur config show                         # the configuration in use
muthur config validate                     # check ~/.config/muthur/config.toml
muthur wiki search shortcuts               # offline manual and survival archive
muthur package list                        # installed content packs
muthur permissions check "rm -rf /tmp/x"   # why a command needs confirmation
muthur --help                              # everything else
```

### Text interface

`muthur shell` is MUTHUR without a desktop, laid out like the desktop edition and drawn with characters: real shells in tabs and split panes, the system panel, the network, the assistant, the file manager, web pages as text, the 19 themes and the start sequence. It runs on the Linux console, in kmscon, over SSH and in any terminal, with 16 colours and a plain console font if that is all there is. **Ctrl+Space** opens the commands (`T` new tab, `D` and `S` split, arrows move between panes, `A` assistant, `F` files, `G` web tab, `M` theme, `Q` power menu). See [docs/TEXT_INTERFACE.md](docs/TEXT_INTERFACE.md). A prototype that draws this same interface as pixels, without a desktop, is described in [docs/OWN_RENDERER.md](docs/OWN_RENDERER.md).

### Light GUI

`muthur-kms` shows the same interface as pixels, straight to the screen through the kernel, with no X, Wayland or browser: the globe, smooth charts, file icons, a keyboard on the screen, a mouse, the desktop edition's typefaces and its glow. The text-only ISO starts it on the first screen where it can draw and the text interface where it cannot. It has only been run in virtual machines so far. See [`docs/OWN_RENDERER.md`](docs/OWN_RENDERER.md).

### Live ISO

A bootable MUTHUR OS image can be built from [`distro/`](distro/README.md) in three presets: terminal-only, booting straight into the fullscreen session, or a locked-down kiosk of that session. Every image includes `muthur-install`, which copies the running live system onto a disk with no network needed; it erases the chosen disk. It shows what is on every disk first and wants the name of the disk typed out. `muthur-update` updates an installed system and takes a bad update back (see [`docs/UPDATES.md`](docs/UPDATES.md)). From the session and kiosk images you choose what to install: terminal only, desktop or kiosk.

### Other commands

| Command | What it does |
|---|---|
| `muthur-ui enable` / `disable` | Turn start-at-boot on or off |
| `muthur-ui status` | Show whether start-at-boot is on and which login system you use |
| `kys` | Shut down after a 10-second countdown (Ctrl+C cancels) |

---

## Themes

Pick a theme in the first-boot setup or under **+ SETTINGS > STYLE**. Every theme has status colours, so alerts read the same in all of them:

| Colour | Meaning | Example |
|---|---|---|
| Green | OK | Network online, CPU at 20% |
| Orange | Worth a look | Disk 80% full, a process using 50% CPU |
| Red | Danger | Disk 95% full, CPU above 90%; an alarm sounds once |

Highlights:

| Theme | Look |
|---|---|
| **MOTHER** | The default green cockpit |
| **GREEN TERMINAL** | Green on pure black, like a classic CRT terminal |
| **GREY OPS** | Neutral grey, so only green, orange and red stand out |
| **AMBER**, **PHOSPHOR**, **CRT REC** | Retro monitor tones |
| **BIOS BLUE**, **CRYO**, **DEEP SEA** | Cool blues |

There are 19 in all, plus a custom theme editor.

---

## Upgrading

```bash
cd Muthur-os-terminal
make update
```

This saves any local changes, pulls the latest version, rebuilds, installs everything the installer installs (app, terminal commands, offline notes, session) and restores your changes. Commits of your own that are not in the official version are kept on a `before-update-...` branch. Your settings, game saves, config and boot setup are not touched.

Installed before 0.2.0? Update once with `git pull` and `./install.sh`: the old `make update` replaced only the app and left the rest at the old version.

For a full reinstall that re-checks dependencies, run `./install.sh` again.

---

## Kiosk mode

`muthur-ui enable` on a greetd system already runs MUTHUR as the whole desktop. To also block keyboard shortcuts that could leave the session:

```bash
# Read the guide first:
cat ~/.config/muthur/kiosk/README-KIOSK.md

# Then apply the lockdown:
sudo cp ~/.config/muthur/kiosk/muthur-kiosk.conf /etc/systemd/logind.conf.d/
sudo cp ~/.config/muthur/kiosk/99-muthur-kiosk.conf /etc/sysctl.d/
sudo sysctl --system
sudo systemctl restart systemd-logind
```

To get out of a locked-down kiosk, boot into recovery mode from GRUB, SSH in from another computer, or boot from a USB drive.

---

## Configuration

### AI model

The default model is `llama3.2`. To change it, create `~/.config/muthur/config.toml`:

```toml
[ai]
model = "llama3.1"
base_url = "http://localhost:11434"
```

Or set it for one run:

```bash
MUTHUR_AI_MODEL=mixtral muthur
```

All options are in [`examples/config.toml.example`](examples/config.toml.example).

### Security overrides

By default MUTHUR refuses unsafe web schemes, fetching from private network addresses, browsing outside your files, and showing hidden files. To loosen one on purpose:

```bash
MUTHUR_ALLOW_PRIVATE_FETCH=1 muthur
MUTHUR_ALLOW_FULL_FS=1 muthur
MUTHUR_SHOW_HIDDEN_FILES=1 muthur
```

---

## Troubleshooting

### The window is blank or silent

GStreamer audio is missing. Re-run `./install.sh`, or install it yourself:

```bash
sudo pacman -S gst-plugins-base gst-plugins-good                        # Arch
sudo apt install gstreamer1.0-plugins-base gstreamer1.0-plugins-good    # Ubuntu/Debian
sudo dnf install gstreamer1-plugins-base gstreamer1-plugins-good        # Fedora
```

### The boot session ends at a text login prompt

Check the session log:

```bash
cat ~/.local/state/muthur/session.log
```

In virtual machines and on machines without a GPU render node, the session switches to software rendering by itself. If your GPU works but is detected wrongly, set `MUTHUR_HARDWARE_RENDER=1`.

### "Failed to initialize GTK" on launch

MUTHUR needs a display (X11 or Wayland). On a text-only system, re-run `./install.sh` without `--no-boot`: it installs greetd and cage and boots straight into MUTHUR. To start the fullscreen session once by hand from a text console:

```bash
muthur-session
```

### "Session closed" appears immediately

Your login shell is missing:

```bash
echo $SHELL                  # should print a shell path
sudo pacman -S bash          # Arch
sudo apt install bash        # Ubuntu/Debian
sudo dnf install bash        # Fedora
```

### AI panel shows "ERROR"

Ollama is not running:

```bash
ollama serve
curl http://localhost:11434    # should answer "Ollama is running"
```

### Black screen or graphics glitches

Check that your GPU supports OpenGL 3.0:

```bash
glxinfo | grep "OpenGL version"
```

On older GPUs, use the safe renderer:

```bash
MUTHUR_SAFE_RENDER=1 muthur
```

In a virtual machine MUTHUR does this by itself and turns off glow and motion, which keeps typing fast.

### Build fails

Install the build libraries, then re-run `./install.sh`:

```bash
# Ubuntu/Debian
sudo apt install build-essential libgtk-3-dev libwebkit2gtk-4.1-dev librsvg2-dev libssl-dev

# Arch
sudo pacman -S base-devel gtk3 webkit2gtk-4.1 libappindicator-gtk3 librsvg openssl

# Fedora
sudo dnf install gcc gcc-c++ make gtk3-devel webkit2gtk4.1-devel librsvg2-devel openssl-devel
```

If the build says `cargo: command not found` right after Rust was installed, open a new terminal or run `source ~/.cargo/env`.

### nvm fails with a "PREFIX environment variable" error

The installer clears these for you. If you run nvm yourself:

```bash
unset PREFIX NPM_CONFIG_PREFIX npm_config_prefix
```

---

## Uninstalling

```bash
make uninstall       # stop MUTHUR starting at boot, then remove the commands, content packs and app menu entry
```

`make uninstall` asks before removing anything and offers to delete crash reports in `~/.config/xKOR_3RR0R`.

Before it removes the commands, it undoes the boot setup, so the machine does not boot into commands that are gone:

- The autostart entry `~/.config/autostart/muthur-autostart.desktop` is removed.
- If greetd starts MUTHUR, `/etc/greetd/config.toml` is restored from `/etc/greetd/config.toml.muthur-backup`. A greeter you had set up yourself keeps running. If greetd was only there for MUTHUR, it is disabled, and you get the normal text login back. The same goes for seatd, which versions before 0.2.0 switched on.
- Removing a custom-prefix install leaves greetd alone while a `/usr/local` install still uses it.

It looks in the folder the installer recorded in `~/.config/muthur/install-prefix`, then `MUTHUR_PREFIX`, then `/usr/local`, and uses sudo only outside your home folder. A default `/usr/local` install also loses its boot session files in `/usr`. If you used `--prefix` and the record is missing, name the folder yourself:

```bash
./scripts/uninstall.sh --prefix ~/.local
```

Your settings in `~/.config/muthur` stay unless you remove them:

```bash
rm -rf ~/.config/muthur
```

---

## Development

```bash
git clone https://github.com/krko2n/Muthur-os-terminal.git
cd Muthur-os-terminal
npm install
npm run tauri dev
```

This opens MUTHUR with hot reload: frontend changes appear instantly.

### Checks

Run these before opening a pull request; CI runs the same:

```bash
npm test                      # unit and smoke tests (needs cargo for the terminal program)
npm run lint                  # TypeScript type check
npm run format:check          # formatting
npm run installer:check       # installer options and syntax
npm run check:readme-stats    # README code stats are current (update: npm run update:readme-stats)
npm run build                 # the Rust tests need the built frontend
cd src-tauri
cargo test
cargo clippy --all-targets --all-features -- -D warnings
cargo fmt -- --check
```

### Project structure

```
crates/muthur-core/src/   Rust backend shared by the terminal program and the app
  pty.rs                  Terminal sessions
  system.rs               System stats
  ai.rs                   Ollama client and offline archive for the AI panel
  fetch.rs                Outbound HTTP for the browser, AI and globe
  browser.rs              HTML parser for the text browser
  ascii_image.rs          Image-to-braille converter
  files.rs                File manager backend
  offline_pack.rs         Offline pack status
  power.rs                Shut down or restart
  crash.rs                Crash reports
  config.rs, doctor.rs, status.rs, wiki.rs, packages.rs, permissions.rs
                          What the muthur commands do
  command_safety.rs       Warnings about destructive commands
crates/muthur-tui/src/    The text interface behind `muthur shell`
  app.rs                  Tabs, panes and their shells
  layout.rs               Split panes in whole characters
  keys.rs                 The command key and what keys send to programs
  screen.rs               What a program in a pane has drawn
  panels.rs, ui.rs        System panels, tabs, status lines
  theme.rs                Colours and symbols for each kind of screen
  terminal.rs             Taking the terminal and giving it back
crates/muthur-kms/src/    The light GUI: MUTHUR's own renderer (pixels through DRM/KMS)
crates/muthur-cli/src/    muthur, the terminal program (needs no Node.js)
src-tauri/src/            Desktop app
  main.rs                 App setup
  commands.rs             What the interface can ask the backend for
  render_profile.rs       Safe renderer for VMs and old GPUs

src/                      React frontend
  App.tsx                 Layout, stats polling, alarms
  theme.ts                Themes, fonts, layouts, status colours
  audio.ts                Sound packs
  core/                   Logic shared by the GUI and the CLI
  cli/                    Node.js version of the muthur commands, no longer shipped (see its README)
  components/
    Terminal.tsx          Tabs: shells, browser, settings
    terminal/             Shell, browser and game tabs
    SetupCard.tsx         First-boot setup tab
    OperationsDeck.tsx    Settings tab (style, layout, system, offline, games, notes)
    deck/                 One file per settings section
    CommandPalette.tsx    F1 search
    LoadingScreen.tsx     Boot log
    NativeHeader.tsx      Top status bar
    LeftPanel.tsx         Clock, hardware, CPU, memory, storage, processes
    RightPanel.tsx        Globe, network, AI
    BottomPanel.tsx       File manager and keyboard
    Keyboard.tsx          On-screen keyboard
    PanelBoundary.tsx     Keeps one crashed panel from blanking the screen

packaging/                System integration
  muthur-session          Fullscreen boot session (cage)
  bin/muthur-ui           Start-at-boot manager
  bin/kys                 Shutdown command
  kiosk/                  Lockdown configs
  arch/PKGBUILD           Arch package

distro/                   Bootable MUTHUR OS live ISO (archiso profile and presets)
scripts/install.sh        The installer
tests/                    Unit tests
```

---

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). In short:

- Conventional commits (`feat:`, `fix:`, `docs:`)
- No emojis anywhere
- Rust: `rustfmt` and `clippy -D warnings`
- TypeScript: Prettier and ESLint
- Colours only through the theme's CSS variables

---

## License

MIT - see [LICENSE](LICENSE).

---

<div align="center">

**INTERFACE 2037 READY**

[Report a bug](https://github.com/krko2n/Muthur-os-terminal/issues) | [Request a feature](https://github.com/krko2n/Muthur-os-terminal/issues) | [Discussions](https://github.com/krko2n/Muthur-os-terminal/discussions)

---

<!-- MUTHUR-STATS:START -->
![Lines of Code](https://img.shields.io/badge/lines%20of%20code-57%2C981-c9d1d9?style=flat-square&labelColor=161b22)
![Project Files](https://img.shields.io/badge/project%20files-320-c9d1d9?style=flat-square&labelColor=161b22)
<!-- MUTHUR-STATS:END -->

</div>
