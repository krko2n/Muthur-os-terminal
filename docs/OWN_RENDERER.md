# MUTHUR's light GUI: its own renderer

`muthur-kms` draws MUTHUR's interface as pixels, straight to the screen
through the kernel's mode setting (DRM/KMS), and reads the keyboard and the
mouse from the kernel itself. There is no X, no Wayland, no browser and no
desktop toolkit underneath: the program asks the kernel for the screen, paints
into a buffer in memory, and the graphics card shows it.

It is the same interface as `muthur shell`, with what a screen of pixels adds:
the globe, smooth charts, file icons, a keyboard on the screen, a mouse
pointer, the desktop edition's typefaces and its glow. The live ISO starts it
on the first screen where it can draw, and the text interface where it cannot
(see [distro/README.md](../distro/README.md#the-first-screen)). `muthur shell`
does not need it.

It has only been run in virtual machines so far. What that leaves unproven is
listed under [Not proven on real hardware](#not-proven-on-real-hardware).

![The light GUI on the trial ISO in a virtual machine: shells in the middle, the clock, charts and processes on the left, the globe, the network and the assistant on the right, file tiles and the keyboard below](screenshots/own-renderer.png)

## One interface, two ways to show it

`muthur shell` draws into a grid of cells (Ratatui's buffer) and hands the
cells that changed to a backend. For the text interface the backend writes
them to a terminal. `muthur-kms` is a second backend that paints them as
pixels. Where a part of the screen is more than cells, the interface also
describes a **picture** for it (a chart through these values, the globe at
this turn, an icon, a frame around a key) and the place it covers in cells.
A terminal ignores the pictures and shows the cells under them; the renderer
draws them over the cells. So there is one interface, and nothing of it is
written twice.

| Part | Where | What it does |
|---|---|---|
| The interface | `crates/muthur-tui` | Panels, shells, settings, mouse targets, pictures as descriptions |
| Cells to pixels | `crates/muthur-kms/src/raster.rs` | Typeface, colours, glow, scan lines, cursor, pointer, what changed |
| Pictures | `crates/muthur-kms/src/pictures.rs`, `canvas.rs`, `globe.rs` | Charts, dots, icons, frames, large letters, the globe |
| Typefaces | `crates/muthur-kms/src/fonts.rs` | The five typefaces of the desktop edition, cell size, fallbacks |
| Drawn symbols | `crates/muthur-kms/src/shapes.rs` | Lines, blocks, shades and arrows that fill their cell exactly |
| The second backend | `crates/muthur-kms/src/backend.rs` | Ratatui's cells and the pictures in, pixels out |
| The screens | `crates/muthur-kms/src/kms.rs` | DRM/KMS, buffer swaps, graphics mode of the console, console switching |
| Keyboard and mouse | `crates/muthur-kms/src/input.rs` | The kernel's input devices, layouts, the pointer |
| After a crash | `crates/muthur-kms/src/watch.rs` | The process that waits and puts the console right |

The renderer is about 7,600 lines, tests included. At run time it needs the C
library and nothing else: no libdrm, no libinput, no xkbcommon, no FreeType,
no fontconfig, no Mesa.

## Compared with the desktop edition

Every feature of the desktop edition, and what the light GUI does about it.
"Text too" means `muthur shell` has it as well.

| Desktop edition | Light GUI |
|---|---|
| Layout: header, left panel, terminal, right panel, deck | The same division, from 120 by 34 cells (960 by 612 pixels with the usual letters). Smaller screens get the text interface's division. |
| Header with CPU, RAM, network, uptime, power, host, clock | Works. Text too. |
| Large clock, date, uptime, power, online state | Works, the clock in large letters of the chosen typeface. |
| Hardware (maker, model, type) | Works. Text too. |
| CPU line chart | Works: a smooth line over a faint fill. |
| Memory field of 320 dots | Works: 40 by 8 dots. |
| Storage bars and the process list | Works. Text too. |
| Globe with earthquakes and the space station, its two modes and refresh | Works: coastlines drawn in at the start, turning, marks from the same two public feeds, `QUAKES`, `STATION`, `REFRESH`. Without a network it says so and shows no marks. |
| Network panel with a chart mirrored for down and up | Works. |
| Assistant (`# goal`, `wiki`, `web`, `fetch`, local AI) | Works. Text too. |
| Shells in tabs and split panes | Works. Text too. |
| Web tabs | Pages as text. Text too. Pictures in pages are a line that says what they show (see below). |
| File manager: icons in a grid or a list, hidden files, opening files | Works: nine kinds of icon, `HIDDEN`, `LIST`/`GRID`, a click chooses and a second one opens. |
| Keyboard on the screen: 14 layouts, privacy, gaming preset | Works: the same 14 layout files, keys light up as they are typed, a click types, `PRIVACY` hides typing, `WASD ARROWS` is the gaming preset. |
| Settings tab | Works, as one list with the same sections: style, loadouts, layout, system, notes, bookmarks, keys. Text too (Ctrl+Space, `K`, "Settings"). |
| Command palette (F1) | Works: F1 or Ctrl+Shift+K. Text too, behind Ctrl+Space and `K`. |
| Shortcuts (Ctrl+Shift+T, W, D, S, C, V, L, P, Ctrl+Shift+arrows) | Work, because the GUI reads the keyboard itself. Ctrl+Space and a key works as well. |
| Mouse: tabs, panes, buttons, wheel, selecting text, middle-click paste | Works. Programs that ask for the mouse (htop, vim) get it; Shift keeps it for selecting. |
| Copy and paste | Works inside MUTHUR: what is selected is copied, Ctrl+Shift+V or the middle button pastes. There is no other program to share a clipboard with. |
| Mouse pointer in the theme colour | Works: one arrow. The desktop's choice of pointer shapes is not built. |
| 19 themes | Work. Text too. |
| Own colours | A switch for colours saved in `interface.toml`. Editing them in the GUI is not built: it needs a colour picker. |
| Typefaces (5) | Work: Share Tech Mono, Orbitron, Rajdhani, Audiowide, BIOS. |
| Terminal profiles (6): letter size and cursor shape | Work: block, underline and bar cursors; a profile with larger or smaller letters changes the size of the cells. |
| Layout presets (5) and borders dragged with the mouse | Work, within the same limits as the desktop's sliders. |
| Loadouts (8) | Work. |
| Glow | Works. |
| Scan lines | Work. The desktop's flicker and glitch animations are not built: they would repaint the whole screen many times a second on the processor. |
| Performance mode | Works: no glow, no scan lines, the globe stands still. |
| Cinematic mode | Works as more contrast. |
| Start sequence and its presets (core, BIOS, CRT, silent) | Work. Text too. |
| Greeting after the start | Works as a line at the bottom. The panels sliding in is not built. |
| Power menu with a countdown | Works. Text too. The desktop's full-screen shutdown animation is not built. |
| Tabs restored at the next start | Works: the shells open in the folders they were in. Text too. |
| Settings exported and imported | Works: `~/muthur-settings.toml`. Text too. |
| Notes and bookmarks | Work, in the settings. Text too. |
| Sounds and sound packs | Not built. The GUI has no sound output, and where the ten sound files come from is not settled. |
| The three games | Not built. They are canvas programs of the desktop app and would each have to be written again. |
| Offline map viewer (MBTiles) | Not built. It needs a reader for the map database and a decoder for its picture tiles, which the GUI does not have. |
| Pictures in web pages | Not built, for the same reason: no picture decoder. |
| First-run setup card | Not built. The same choices are in the settings. |
| Offline pack tab | Not built. `muthur pack` and the assistant's `wiki` reach the packs. |

## Keyboard and mouse

The GUI reads the keyboard and the mouse from the kernel's input devices
(`/dev/input/event*`) and takes the keyboard away from the console while it
runs, so that nothing typed in MUTHUR reaches the login behind it.

- **Layouts.** The 14 layouts of the on-screen keyboard are also the key maps
  of the real one, chosen in the settings or with the button on the keyboard
  panel. Right Alt is AltGr where the layout has a third level. Not built:
  dead keys and compose sequences, and the Caps Lock light.
- **Shortcuts.** It can tell Ctrl+Shift+T from Ctrl+T, which a console cannot.
- **Other consoles.** Ctrl+Alt+F1 to F12 switch consoles, as they do on a
  text console; coming back repaints everything.
- **Mice.** Mice, tablets and touch screens (a touch is the left button), and
  touchpads (a tap clicks, two fingers scroll). New devices are found within
  two seconds of being plugged in.
- **Permissions.** Root may read the devices. Another user needs to be in the
  group `input`. Without that the keys come from the console as before, there
  is no mouse, and the program says so when it ends. The screen needs no
  group: the user who is logged in on the console may use the graphics card.

## Screens

- Every connected screen of every graphics card is used. The first one
  decides the size of the interface; the others show the same picture, as
  large as fits, with black bars where the shape differs.
- Each screen has two buffers that are swapped when the screen has finished
  showing a frame, so nothing tears. `MUTHUR_KMS_REPORT=1 muthur-kms` prints,
  at the end, how many frames were shown that way.
- Only the parts of the screen that changed are painted.
- Plugging a screen in or out while it runs is not built: start it again.

## Starting it

```bash
muthur-kms                    # on a console of the machine itself
muthur-kms --screens          # the cards, screens and input devices it finds
muthur-kms --can-draw         # exit code 0 where it could draw; changes nothing
muthur-kms --help             # every option
```

Options: `--font-size <pixels>`, `--no-glow`, `--theme <name>`, `--no-boot`.
The keys are those of `muthur shell`, plus the shortcuts above.

Where it cannot draw (a terminal window, a remote login, inside kmscon or
tmux, no graphics card, a screen held by another program) it starts the text
interface instead and says why when that ends.

The renderer runs in a child process. If it crashes or is killed, the process
that waited puts the console back to text, gives it its keyboard back and says
so. `muthur-kms --reset-console` does the same by hand.

`muthur-kms --screens` shows what it would use, without drawing:

```text
/dev/dri/card0: driver bochs-drm
  Virtual-1: connected, 1600x900 at 75 Hz, 400x220 mm, letters of 17 pixels
/dev/input/event1: keyboard (AT Translated Set 2 keyboard)
/dev/input/event2: tablet or touch screen (QEMU QEMU USB Tablet)
/dev/input/event4: mouse (ImExPS/2 Generic Explorer Mouse)
```

Without a machine to run it on, the same drawing code writes one frame of the
real interface into a picture, optionally with a settings file:

```bash
cd src-tauri
cargo run --release -p muthur-kms --example picture -- out.ppm 1600 900 17 settings.toml
```

## What it costs

Measured on 2026-12-31 on the live ISO built from this branch, in a QEMU
virtual machine without hardware acceleration, at 1600x900, each once. The
text interface ran inside kmscon, as it does when it is chosen for the first
screen, so its column has two programs.

| | Text interface in kmscon | Light GUI | Light GUI, performance mode |
|---|---|---|---|
| Program size | 6.4 MB, and kmscon with its libraries | 7.1 MB | the same program |
| Memory when idle | 9 MB + 11 MB for kmscon | 37 MB | |
| Memory after 100,000 lines of output | 22 MB + 11 MB | 46 MB | |
| Processor time, 30 s idle (virtual machine) | 0.97 s + 0.27 s | 22.5 s | 1.36 s |
| `seq 1 100000` in a shell (virtual machine) | 0.5 s | 2.1 s | |

- **Idle cost: the globe.** With its defaults the GUI turns the globe twelve
  times a second, with the glow around it, and that is nearly all of its idle
  cost. Performance mode (settings, "no glow, no lines, no motion") stops both
  and brings the GUI to what the text interface costs. The virtual machine
  emulates the processor in software, which is hard on arithmetic like the
  globe's: the same turn, drawn directly on the machine that hosted it (one
  core of a 2.3 GHz Xeon), takes 3.0 ms, which is 4% of one core. What it
  costs on a real computer is not measured.
- **Size.** At run time it needs the C library and nothing else: no libdrm,
  no libinput, no xkbcommon, no FreeType, no fontconfig, no Mesa. The drawing
  loops are built for speed, the rest for size.
- **Memory.** The picture, the glow layer and two buffers for each screen.
  They grow with the number of pixels. The process that waits in case of a
  crash takes about 5 MB more.
- **Speed of drawing**, on one core of a 2.3 GHz Xeon, into memory, with the
  letters the ISO chooses (17 pixels): a whole 1600x900 screen with glow in
  20 ms, an ordinary second (clocks and readings) in 12 ms, a turn of the
  globe in 3 ms. Only the parts of the screen that changed are painted.

## Not proven on real hardware

Everything above was run in QEMU virtual machines without hardware
acceleration, on QEMU's `VGA`, `bochs-display` and `virtio-vga` cards (the
kernel drivers `bochs-drm` and `virtio_gpu`). Not tried, and so not known:

- **Real graphics cards.** Intel, AMD and Nvidia hardware, laptops' built-in
  panels, screens sharper than 1600 by 900, rotation, screen blanking. The
  renderer only uses what every kernel graphics driver has (a plain buffer,
  classic mode setting, the buffer swap), so it does not depend on a make of
  card, but no real card has shown its picture yet.
- **Two screens on one card.** Two cards with one screen each were run. Two
  outputs of the same card use the same code and were not run: QEMU's card
  with two outputs reports the second as not connected when it has no window
  to show it in.
- **Real keyboards, mice, touchpads and touch screens.** QEMU's keyboard,
  mouse and tablet were run. The touchpad and touch-screen handling is only
  covered by tests that feed it recorded-style events.
- **Speed.** Without acceleration the numbers only compare one build with
  another.
- **An installed system on a real computer.** `distro/test-install.sh`
  installs the ISO onto a virtual disk, with BIOS and with UEFI, and checks
  that the GUI opens for the new user after the password and draws on the
  graphics card. That user is not in the group `input` (see below), so it has
  the console's keys and no mouse.

## What is still missing

- Dead keys and compose sequences; the Caps Lock light.
- Screens plugged in or out while it runs.
- Fonts for scripts beyond Latin with Czech and the like: other symbols come
  from DejaVu, Liberation or Noto Sans Mono if installed, else they are a
  hollow box. No bold face (bold is the letter drawn twice), no marks that
  combine with a letter, no right-to-left text, no emoji.
- Taking the screen and the input devices through the login service, as
  desktops do, instead of needing root or the group `input`.
- The Debian package and `install.sh` do not install `muthur-kms`; the Arch
  package and the ISO do.
- `muthur-install` puts the user it creates into the group `input` only for
  the desktop and kiosk editions. On an installed text-only system that user
  therefore gets the GUI with the console's keys and without a mouse, until
  `sudo usermod -aG input <user>` and a new login.
- The features marked "Not built" in the table above.

## Testing

- `crates/muthur-kms` has 79 tests that need no graphics card: cells to
  pixels, typefaces and profiles, drawn symbols, every kind of picture, the
  globe, the glow, scan lines, the cursor shapes, the pointer, the copy for a
  second screen, sending only what changed, the backend under Ratatui, key
  codes to keys in every layout, mice, tablets and touchpads from their
  events, the size of letters for a screen, and the process that waits for
  the renderer.
- `crates/muthur-tui/tests/interface.rs` runs the interface on a screen of
  pixels with real shells: the pictures it reports, mouse on tabs, panes,
  tiles, keys and borders, wheel and selection, the globe against stand-in
  feeds, the settings and the restored tabs.
- `kms.rs` and the device reading in `input.rs` talk to a real machine and
  have no automated test of their own. `distro/test-iso.sh` boots the ISO in
  a virtual machine and checks that the GUI starts on the first screen, that
  the console's keyboard is off while it runs, that the text interface takes
  over when the GUI is killed, when it cannot draw and when text is chosen.
- By hand in a virtual machine (QEMU, 1600 by 900): typing through the
  devices, the tablet and the mouse pointer, clicks on the on-screen keys,
  wheel, drag selection, the palette and the settings, performance mode,
  switching to another console and back, leaving, a hard kill, two graphics
  cards, the `virtio-vga` card, an ordinary user without the group `input`,
  and the German layout.
