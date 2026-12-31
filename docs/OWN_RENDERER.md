# MUTHUR's own renderer (prototype)

`muthur-kms` draws MUTHUR's interface as pixels, straight to the screen
through the kernel's mode setting (DRM/KMS). There is no X, no Wayland, no
browser and no desktop toolkit underneath: the program asks the kernel for the
screen, paints into a buffer in memory, and the graphics card shows it.

This is a **prototype**. It exists to answer two questions before a full
version is built: can the renderer show the same interface as `muthur shell`
without a second copy of it, and what does it cost. Both are answered below.
The Arch package, and so the ISO, carries it as an extra command for trying it
on real machines. Nothing starts it by itself, and `muthur shell` does not
need it.

![The interface drawn by the prototype: the same panels and shells as the text interface, in the desktop edition's typeface, with a glow around everything that is lit](screenshots/own-renderer-prototype.png)

## One interface, two ways to show it

Yes: it is the same interface code, not a copy.

`muthur shell` draws into a grid of cells (Ratatui's buffer) and hands the
cells that changed to a backend. For the text interface the backend writes
them to a terminal. `muthur-kms` is a second backend that paints them as
pixels. The interface cannot tell the two apart, so every panel, key, theme
and shell of `muthur shell` is there without a line of it being repeated:

| Part | Where | What it does |
|---|---|---|
| The interface | `crates/muthur-tui` | Unchanged. `muthur_tui::run_on` runs it on any backend. |
| Cells to pixels | `crates/muthur-kms/src/raster.rs` | Typeface, colours, the glow, the cursor, what changed |
| Drawn symbols | `crates/muthur-kms/src/shapes.rs` | Lines, blocks, shades and arrows that fill their cell exactly |
| The second backend | `crates/muthur-kms/src/backend.rs` | Ratatui's cells in, pixels out |
| The screen | `crates/muthur-kms/src/kms.rs` | DRM/KMS, graphics mode of the console, console switching |
| After a crash | `crates/muthur-kms/src/watch.rs` | The process that waits and puts the console right |

The renderer is about 2,800 lines, tests included.

## What the prototype shows

- **Real shells.** The same pseudo-terminals as `muthur shell`: tabs, split
  panes, vim, htop.
- **Live panels.** All of them, since it is the same interface.
- **What text cannot do:**
  - a **glow** around everything that is lit, in the colour it is lit in;
  - the **desktop edition's typeface** (Share Tech Mono) instead of the
    console font, at any size (`--font-size`);
  - lines that meet, bars that are solid and shades that are even tones,
    because they are drawn and not taken from a font;
  - the exact theme colours on the plain console, which has 16 of its own.
- **Falling back to text.** Where it cannot draw (a terminal window, a remote
  login, inside kmscon or tmux, no graphics card, a screen held by another
  program) it starts the text interface instead and says why when that ends.
- **Console switching.** Ctrl+Alt+F2 hands the screen to the other console;
  coming back repaints everything.
- **Letters as large as the screen needs.** 16 pixels on an ordinary monitor,
  more on a sharper screen, from the size the screen reports.
- **A console that comes back.** The renderer runs in a child process. If it
  crashes or is killed, the process that waited puts the console back to text
  and says so.

## Trying it

```bash
cd src-tauri
cargo build --release -p muthur-kms
# On a console of the machine itself (not in a terminal window):
./target/release/muthur-kms
```

It needs to be allowed to open `/dev/dri/card*`: root, the `video` group, or
a login on the machine's own console. Options: `--font-size <pixels>`,
`--no-glow`, `--theme <name>`, `--no-boot`. Keys are those of `muthur shell`.

On a system that already shows `muthur shell` on its first screen, switch to
the second screen with Ctrl+Alt+F2, log in and type `muthur-kms`. Leaving it
(Ctrl+Space, `Q`, `L`) gives the text login back, and Ctrl+Alt+F1 returns to
the first screen.

`muthur-kms --screens` lists the graphics cards, their drivers and the screens
it finds, without drawing anything:

```text
/dev/dri/card0: driver bochs-drm
  Virtual-1: connected, 1600x900 at 75 Hz, 400x220 mm, letters of 17 pixels
```

If something goes wrong on a machine, this output says what it was tried on.

Without a machine to run it on, the same drawing code can write one frame of
the real interface into a picture:

```bash
cargo run --release -p muthur-kms --example picture -- out.ppm 1600 900
```

## What it costs

Measured on 2026-12-30 with the release build, at 1600x900.

| | Text interface | Own renderer | Own renderer, no glow |
|---|---|---|---|
| Program size | 6.3 MB | 8.1 MB | the same program |
| Memory when idle | 10 MB | 27 MB | 27 MB |
| Memory after 100,000 lines of output | 27 MB | 44 MB | 43 MB |
| Processor time, 30 s idle (virtual machine) | 0.89 s | 1.06 s | 0.75 s |
| Processor time to print 100,000 lines (virtual machine) | 2.37 s | 2.49 s | 2.15 s |

- **Size.** The renderer, its font reader and the typeface add 0.18 MB when
  built for size like the rest. The prototype builds its drawing loops for
  speed, which in this simple setup also changes how the rest of the program
  is built: that is the other 1.6 MB, and whole-screen redraws are four to
  five times faster for it. At run time it needs the C library and nothing
  else: no libdrm, no FreeType, no fontconfig, no Mesa.
- **Memory.** The extra 17 MB are the picture, the glow layer and the screen
  buffer. They grow with the number of pixels. The process that waits in case
  of a crash, added after these measurements, takes about 5 MB more.
- **Processor.** The virtual machine had no hardware acceleration, so its
  numbers are only good for comparing the three columns: the renderer costs
  about what the kernel's own console costs the text interface. Each was
  measured once.
- **Speed of drawing**, on one core of a 2.3 GHz Xeon, into memory: a whole
  1600x900 screen with glow in 12 ms, an ordinary second (clocks and readings)
  in 1.5 ms. At 3840x2160: 70 ms and 4 ms. Only the parts of the screen that
  changed are painted.

## What a full version still needs

**Keyboard.** Keys come from the kernel's console, as for the text interface.
Layouts therefore work as on the console (`vconsole.conf`), but the console
cannot tell some combinations apart (Ctrl+Shift, Ctrl+Arrow), sends no key
releases and has few dead keys. A full version reads the keyboard itself
(evdev with xkbcommon layouts), and the mouse with it.

**Fonts.** One typeface is built in; it covers Latin with Czech and the like.
Other symbols come from DejaVu, Liberation or Noto Sans Mono if they are
installed, else they are a hollow box. Missing: fonts shipped for other
scripts, a bold face (bold is the same letter drawn twice), marks that
combine with a letter, right-to-left text, emoji, and sharper small letters
(a `~` at 16 pixels looks close to a dash).

**Graphics cards.** It uses what every kernel graphics driver has (a plain
buffer and classic mode setting) and paints on the processor, so it does not
depend on a make of card. It was only run on QEMU's virtual card. Not tried:
Intel, AMD and Nvidia hardware, more than one screen (it uses the first that
is connected), plugging a screen in or out, rotation, screen blanking.
Painting is not tied to the screen's refresh yet, so fast scrolling can tear.
Machines whose screen has no kernel mode setting fall back to text.

**Falling back to text.** Done at the start. Not done: when the screen fails
later, and a way to choose text on purpose from `muthur shell` itself.

**Permissions.** It runs as root and as an ordinary user who logged in on the
console (the login service lets that user open the card). An ordinary user
who came another way, for example through `su`, was not tried. Taking the
screen through the login service itself, as desktops do, is not built.

**Effects.** Only the glow is built. The globe, scan lines, smooth charts,
pictures in web pages and icons are now possible but are not there.

**Packaging.** The Arch package installs the command `muthur-kms`; the
Debian package and the installer script do not yet. Nothing starts it at boot.
The typeface (SIL Open Font License, `crates/muthur-kms/fonts/OFL.txt`) is the
one the desktop edition already ships.

## Testing

- `crates/muthur-kms` has 28 tests that need no graphics card: cells to
  pixels, the typeface, drawn symbols, the glow and how far it reaches, the
  cursor, sending only what changed, colours, the backend under Ratatui, the
  size of letters for a screen, and the process that waits for the renderer.
- `kms.rs` talks to a real screen and has no automated test. It was run by
  hand in a virtual machine (Arch Linux, QEMU's `VGA` device, 1600x900):
  start sequence, shells with vim and htop, theme picker, switching to
  another console and back, leaving (the console returns to text), the fall
  back to text inside kmscon, a hard kill (`kill -9`: the console came back
  as text), and all of it again as an ordinary user.
