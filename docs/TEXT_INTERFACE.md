# The text interface

`muthur shell` is MUTHUR without a desktop, laid out like the desktop
edition: real shells in tabs and split panes in the middle, the machine at the
left, the network and the assistant at the right, the file manager below. It
is drawn with characters, so it runs on the Linux console, in kmscon, over SSH
and in any terminal window. It needs no X, Wayland, browser or Node.js.

![muthur shell in kmscon: large clock, hardware, CPU, memory field, storage and processes at the left; shells in panes in the middle; network and the assistant at the right; the file manager below](screenshots/text-interface-kmscon.png)

The same on the plain Linux console, with 16 colours and a Latin-2 console font:

![muthur shell on the Linux console with the same layout](screenshots/text-interface-console.png)

## Starting it

```bash
muthur shell                      # start it
muthur shell --theme amber        # one of the 19 themes, for this run
muthur shell --no-boot            # skip the start sequence
muthur shell --colors 16          # 16, 256 or full, instead of what was detected
muthur shell --glyphs plain       # plain or rich, instead of what was detected
muthur shell --help               # the options, the keys and the theme names
```

It refuses to start when it is not on a terminal (for example in a pipe) and
changes nothing in that case.

The text-only MUTHUR ISO and the systems installed from it open it on the first
screen at startup: see [distro/README.md](../distro/README.md#the-first-screen).

It starts with the start sequence of the desktop edition: the mark, a log with
a progress bar, then the name. It takes about three seconds and any key skips
it. Every line of the log is something that was found on this machine (kernel,
processor cores, memory, volumes, network address, the screen and its
colours); nothing in it is made up.

## What is on the screen

| Where | What | Desktop edition |
|---|---|---|
| Top line | `MUTHUR`, CPU, RAM, network rates, uptime, power, `LIVE`, host and clock | Header |
| Left | Large clock, date and uptime, power and `ONLINE`/`OFFLINE`, hardware (maker, model, type), CPU graph, memory field of dots, storage, processes | Left panel |
| Middle | Tabs; each tab holds shells in split panes, or one web page | Terminal with tabs |
| Right | Network (state, addresses, rates, graph) and the assistant | Right panel, without the globe |
| Bottom | File manager | Deck, without the on-screen keyboard |
| Last line | What the keys do now, messages and alerts | Status line and pop-ups |

The screen decides how much of this fits:

| Screen | Shown |
|---|---|
| Under 100 columns or 16 rows | The top line and the shells. `B` shows the left panel when 71 columns are there. |
| From 100 by 16 | The left panel, with the network in it |
| From 150 columns | The right panel too |
| From 40 rows | The file manager too |

On a smaller screen the assistant (`A`) and the file manager (`F`) open over
the shells while they are used, and `Esc` puts them away. The smallest usable
screen is 20 by 6 characters.

### The assistant

The same commands as in the desktop edition, answered by the same code:

| Typed | What happens |
|---|---|
| `# goal` | The local AI suggests a command. Risky ones come with a warning. MUTHUR never runs a suggestion; you type it yourself. |
| `wiki topic` | Search of the offline archive. Needs no AI. |
| `web words` | Opens a web tab with a search for the words. |
| `fetch address` | Shows the start of that page as text in the panel. |
| Anything else | A question for the local AI (Ollama). `Esc` stops a running question. |

The first line of the panel says whether the local AI answers. Without it the
archive search still works.

### The file manager

It shows the folder of the focused shell and follows it. Arrows move, `Enter`
opens: a folder is shown and the shell is taken there (only when the shell is
waiting at its prompt), a file opens in your editor (`$EDITOR`, else micro,
nano, vim or vi) in a tab of its own. `Backspace` goes up, `H` shows hidden
files, `R` reads the folder again, `Esc` returns to the shell.

### Web tabs

Pages are read by the core's text browser and shown as text, with links
numbered. `G` (or `/`) types an address or search words, `E` edits the current
address, `Tab` goes to the next link and `Enter` follows it, a number and
`Enter` follows that link, `Backspace` goes back, `R` reads the page again,
arrows and `PgUp`/`PgDn` scroll. A new tab shows the built-in manual, which
needs no network.

### Themes

All 19 themes of the desktop edition, with the same colours. `M` after
Ctrl+Space opens the picker: the arrows try a theme on the live screen,
`Enter` keeps it, `Esc` goes back. A kept theme is saved in
`~/.config/muthur/interface.toml` and used at the next start; `config.toml` is
never rewritten. On the 16 colours of the Linux console each theme gets the
nearest console colours.

### Power

`Q` after Ctrl+Space opens the power menu: `L` leaves MUTHUR, `P` powers the
machine off, `R` restarts it. Power off and restart count down five seconds
first, and any key stops them.

### Alerts

When the processor or the memory goes over 90 %, or a disk over 95 %, the last
line says so in red, once.

## Keys

Everything you type goes to the shell in the focused pane, or to the panel
that has the keys (the last line names it). One key is kept for MUTHUR:
**Ctrl+Space** opens the commands, and the next key picks one.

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
| `A` | Type into the assistant |
| `F` | Use the file manager |
| `G` | Open a web tab |
| `B` | Panels on or off |
| `M` | Choose a theme |
| `K` | All commands: type to find one, arrows choose, `Enter` does it. The settings, themes, loadouts and layouts are in that list. |
| `Q` | Power menu: leave, power off, restart |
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

Rich screens get finer graph steps (eighth blocks), a clock of half blocks,
round dots in the memory field and `…` where text is cut.

## Compared with the desktop edition

Side by side with the desktop edition (see the screenshot in the
[README](../README.md)), the text interface has the same regions in the same
places, the same panels with the same readings, the same assistant commands,
the same themes and the same start sequence in three steps.

What a screen of characters cannot reproduce, and what was left out:

| Desktop edition | Text interface |
|---|---|
| Globe with earthquakes and the space station | Not shown. A sphere needs pixels. |
| Glow, scan lines, CRT and glitch effects | None. A character cell has one colour and no blur. |
| Typefaces and the choice of typeface | The font is the console's. MUTHUR cannot change it. |
| Smooth line charts | Bar graphs, one column per reading, in the steps the font has |
| Memory field of 320 dots | 42 dots on three lines (more would not be readable) |
| Sounds | None |
| On-screen keyboard | Not shown: it is for touch and mouse |
| Mouse: clicking, dragging borders | Keys only |
| File icons in a grid | Names in columns; folders in the theme colour |
| Pictures in web pages | A line that says what the picture shows |
| Shortcuts such as `Ctrl+Shift+T`, `F1` | Ctrl+Space, then a key (see above) |
| Tabs restored at the next start | The shells open in the folders they were in (a switch in the settings) |
| Settings tab | One list with the same sections, opened from the commands: Ctrl+Space, `K`, "Settings". What is about pixels (typeface, letter size, layout shares, effects) only shows in the light GUI. |
| Exact theme colours | Exact in kmscon and 24-bit terminals; nearest of 16 on the Linux console |
| Boot presets (BIOS, CRT, silent) | The same four, chosen in the settings; every line is still a real fact |
| The small game | Not built |

MUTHUR's light GUI, `muthur-kms`, shows this same interface as pixels and
adds most of what this table says a screen of characters cannot do: the
globe, smooth charts, file icons, the keyboard on the screen, the mouse, the
typefaces and the glow, still without a desktop. See
[OWN_RENDERER.md](OWN_RENDERER.md).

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
  the bytes sent for each key, colour and symbol fallback for every theme,
  the panels, the assistant, the file manager, web pages, the start sequence
  and the screen model (including the probes above).
- `crates/muthur-tui/tests/interface.rs`: the interface with real shells:
  typing, tabs, splits, resizing, scrollback, closing, a full-screen program,
  the file manager leading and following a shell, a file opened in an editor,
  the assistant and web tabs against a stand-in server on this machine, the
  theme picker and the power menu. The power menu of the tests is never
  connected to the machine.
- `crates/muthur-tui/tests/terminal.rs`: a crash on a real pseudo-terminal
  gives the terminal back.
- `crates/muthur-cli/tests/shell.rs`: the real `muthur shell` program on a
  pseudo-terminal: the start sequence, leaving, a signal, a named theme, the
  plain console (every colour and symbol it is sent), refusing to start
  without a terminal.

It was also run by hand on Arch Linux in a virtual machine, on the plain
console (`TERM=linux`, font Lat2-Terminus16) and in kmscon 10 (which sets
`TERM=kmscon` and `COLORTERM=truecolor`), with vim, htop and less in panes.

## Limits of this version

- No mouse, no copy and paste between panes, no saved layout.
- Keys cannot be configured yet.
- The Linux console keeps its own 16 colours, so a theme there is close but
  not exact, and themes that differ only in shade look alike.
- The assistant needs Ollama on this machine for questions and suggestions;
  web tabs need a network. Both say so when it is missing.
- The Linux console cannot tell some key combinations apart (for example
  Ctrl+Arrow from Arrow); programs in panes get what the console sends.
