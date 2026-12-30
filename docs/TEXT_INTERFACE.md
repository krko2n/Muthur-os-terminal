# The text interface

`muthur shell` is MUTHUR without a desktop: real shells in tabs and split
panes, with live system and network panels around them. It is drawn with
characters, so it runs on the Linux console, in kmscon, over SSH and in any
terminal window. It needs no X, Wayland, browser or Node.js.

![muthur shell in kmscon: side panel with clock, CPU, memory, storage, network and processes; a shell with Czech text, htop and vim in three panes; two tabs](screenshots/text-interface-kmscon.png)

The same on the plain Linux console, with 16 colours and a Latin-2 console font:

![muthur shell on the Linux console with the same panes](screenshots/text-interface-console.png)

This is the first version. It has shell tabs, panes, the panels and the main
theme. The AI, file and web panels of the desktop edition are not in it yet.

## Starting it

```bash
muthur shell                      # start it
muthur shell --colors 16          # 16, 256 or full, instead of what was detected
muthur shell --glyphs plain       # plain or rich, instead of what was detected
muthur shell --help
```

It refuses to start when it is not on a terminal (for example in a pipe) and
changes nothing in that case.

The text-only MUTHUR ISO and the systems installed from it open it on the first
screen at startup: see [distro/README.md](../distro/README.md#the-first-screen).

## Keys

Everything you type goes to the shell in the focused pane. One key is kept
for MUTHUR: **Ctrl+Space** opens the commands, and the next key picks one.

| After Ctrl+Space | What it does |
|---|---|
| `T` | New tab |
| `W` | Close the pane (asks first when a program is running in it) |
| `N`, `P` | Next, previous tab |
| `1` to `9` | Go to that tab |
| `D` | Split to the right |
| `S` | Split downwards |
| Arrows | Move to the pane in that direction |
| `R` | Resize: arrows move the border, `Esc` or `Enter` ends it |
| `PgUp` or `[` | Scroll back: `PgUp`, `PgDn`, arrows, `Home`, `End`; `Esc` returns |
| `B` | Panels on or off |
| `Q` | Quit (asks first) |
| `Esc` | Cancel |
| Ctrl+Space | Send Ctrl+Space itself to the program in the pane |

A shell that exits closes its pane; when the last one closes, MUTHUR ends.

Why one key and not the shortcuts of the desktop edition: a text console
cannot tell `Ctrl+Shift+T` from `Ctrl+T`, and `Ctrl+T` belongs to the shell.
Ctrl+Space arrives as one unambiguous byte on every console and is used by
very few programs.

## What the screen can show

MUTHUR asks the environment what kind of screen it is on (`TERM`, `COLORTERM`)
and adapts:

| Screen | Colours | Symbols |
|---|---|---|
| Linux console (`TERM=linux`), unknown or very old terminals | The 16 console colours | Plain |
| Terminals that say `256color` | 256 | Rich |
| kmscon and others that set `COLORTERM=truecolor` | 24-bit, the exact theme colours | Rich |

On the Linux console:

- Only the 16 colours are used, and only the 8 dark ones as backgrounds,
  because that is what the console has. Bold is shown as the brighter
  colour, which is how the console shows it anyway. Italic and underline are
  left out; the console would replace them with colours of its own.
- Colours that a program in a pane asks for (256 or 24-bit) are shown as the
  nearest console colour. Text never ends up in the colour of its background.
- Only symbols found in the usual console fonts are drawn, including the
  Latin-2 fonts needed for Czech and Slovak: `─ │ █ ░ ▒ ↓ ↑` and ASCII. Those
  fonts have no half blocks, so graphs use a shaded block for the half step.
  Braille is never used.
- Accented letters are shown when the console font has them. For Czech, set
  a Latin-2 font, for example `FONT=Lat2-Terminus16` in `/etc/vconsole.conf`.

Rich screens get finer graph steps (eighth blocks) and `…` where text is cut.

The smallest usable screen is 20 by 6 characters. The side panel appears from
100 columns by 16 rows; below that only the top line shows the readings.

## How the shells are hosted

Each pane is a real pseudo-terminal from the shared core (`muthur-core`, the
same code the desktop edition uses), running your login shell. MUTHUR
contains its own terminal emulator for the panes: the
[`alacritty_terminal`](https://crates.io/crates/alacritty_terminal) library
(Apache-2.0) keeps each pane's screen, and MUTHUR draws those screens with
[Ratatui](https://ratatui.rs).

Three ways were compared before building:

| Way | Result |
|---|---|
| `alacritty_terminal` inside MUTHUR | Chosen. Passed all 8 probes below. |
| `vt100` library inside MUTHUR | Passed 2 of 8. |
| tmux underneath | Not built. MUTHUR would become a set of tmux settings: tmux would own the screen, tabs, panes and keys, the panels would be ordinary tmux panes, and little of it could be tested as our own code. It would also be a poor base for the AI, file and web panels that come later. |

The probes were the things full-screen programs rely on: line-drawing
characters (`ESC ( 0`, used by htop and dialog boxes), insert mode, tab
stops, the scroll region with origin mode, answers to "what are you" and
"where is the cursor" questions (vim waits for them), saving and restoring
the cursor, and re-wrapping long lines when a pane gets narrower.

Programs in the panes see `TERM=xterm-256color`.

## If it exits or crashes

The terminal is given back on every way out: quitting, the last shell
closing, a signal (`SIGTERM`, `SIGHUP`, `SIGINT`) and a crash. On a crash the
screen is restored first and the error is printed after it, with exit code
101. Shells and the programs in them are ended with it.

## How it is tested

`cargo test` in `src-tauri/` (the workspace) runs:

- `crates/muthur-tui/src/*` unit tests: the split layout, key handling and
  the bytes sent for each key, colour and symbol fallback, panels, and the
  screen model (including the probes above).
- `crates/muthur-tui/tests/interface.rs`: the interface with real shells:
  typing, tabs, splits, resizing, scrollback, closing, a full-screen program.
- `crates/muthur-tui/tests/terminal.rs`: a crash on a real pseudo-terminal
  gives the terminal back.
- `crates/muthur-cli/tests/shell.rs`: the real `muthur shell` program on a
  pseudo-terminal: start, quit, signal, the plain console (every colour and
  symbol it is sent), refusing to start without a terminal.

It was also run by hand on Arch Linux in a virtual machine, on the plain
console (`TERM=linux`, font Lat2-Terminus16) and in kmscon 10 (which sets
`TERM=kmscon` and `COLORTERM=truecolor`), with vim, htop and less in panes.

## Limits of this version

- No mouse, no copy and paste between panes, no saved layout.
- Keys and colours cannot be configured yet, and only the main theme exists.
- The Linux console keeps its own 16 colours, so the theme there is close
  but not exact.
- The Linux console cannot tell some key combinations apart (for example
  Ctrl+Arrow from Arrow); programs in panes get what the console sends.
