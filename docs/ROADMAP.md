# Muthur Roadmap

Status as of 2026-11-25. Current version: 0.1.1.

The desktop GUI (Tauri + React) is feature-complete for its first scope. The
terminal-only CLI, offline packages, and Arch distro work are early. Each phase
below is small, testable, and keeps terminal-only mode usable without GUI, AI,
cloud, or network.

## Phase 1: Stabilize (in progress)

Goal: CI green on `main`, and a CLI that can actually be built and run.

- [x] Clear `npm audit` advisories (lockfile-only update).
- [x] Refresh README stats so `check:readme-stats` passes.
- [x] CLI returns its exit code (`muthur bogus` now exits 1).
- [x] `npm run build:cli` builds `dist-cli/muthur.cjs`; `bin` entry `muthur`.
- [x] Runtime CLI test: build and execute the CLI inside `npm test`.
- [ ] Re-run or close the stale Dependabot PRs once `main` is green.

## Phase 2: CLI command coverage (done)

Goal: every planned command group has a working first command. Logic lives in
`src/core` (or `src/security`, `src/packages`) and the CLI handler stays thin.

- [x] `muthur doctor`: node, shell, config (required) plus editor, disk, packs,
  GUI and Ollama (advisory, never failures). `muthur status` reports the same
  readiness.
- [x] `muthur config validate`: syntax errors with line numbers, bad URLs,
  unknown keys.
- [x] `muthur package list` / `inspect <dir>` / `validate <dir>`.
- [x] `muthur permissions list` / `permissions check "<cmd>"` (exit 2 when a
  command needs confirmation).
- [x] `muthur wiki search <words>` / `wiki open <title>` over installed packs.
- [x] Aliases: `info`, `sysinfo`, `conf`, `settings`, `perms`, `pkg`, `check`.
- [x] MUTHUR Manual pack: offline help about MUTHUR itself.

## Phase 3: Installable terminal-only mode

Goal: `muthur` works from a TTY after install, with no display server.

- [x] Installer builds the CLI, installs it as `muthur-cli`, and `muthur <command>` runs it without starting the GUI.
- [x] PKGBUILD builds from source (no release binaries exist) and runs the tests in `check()`.
- [x] CLI and GUI read the same `~/.config/muthur/config.toml`.
- [x] PKGBUILD split into `muthur-cli-git` (Node only: CLI, packs, tools) and
  `muthur-os-terminal-git` (desktop, depends on the CLI).
- [x] Installer installs content packs; uninstaller honours `--prefix`.
- Decide long-term CLI runtime: keep Node, or move core services into a Rust
  crate shared by the Tauri backend and a native CLI binary. Record the
  decision before starting the move.

## Phase 4: GUI hardening

- [x] AI never runs commands: suggestions are shown with a risk warning, and
  GUI-queued commands are typed without Enter (`toQueuedCommand` refuses line
  breaks and control characters).
- Route GUI status panel and Rust stats through the same core contract (no
  duplicated logic).
- Split `src-tauri/src/main.rs` (1,257 lines) into modules.
- [x] Lazy-load the globe/Three.js chunk so startup is lighter (startup JS
  went from ~2.9 MB to ~1.3 MB).
- Rust unit tests for PTY batching, browser HTML parsing, ASCII rendering.
- Session persistence, split panes, configurable themes.

## Phase 5: Offline content packs

- Package loader shared by CLI and GUI.
- Replace survival pack placeholders with real, licensed offline content.
- Make the example terminal game runnable via `muthur package run` (gated by
  package permissions).

## Phase 6: Arch ISO (in progress)

- [x] Bare Core preset: `distro/build-iso.sh` (archiso baseline + MUTHUR
  overlay) and `distro/test-iso.sh` (QEMU serial boot check). See
  `distro/README.md`.
- [x] Terminal + Session preset: boots into the desktop (greetd + cage).
- [x] Kiosk preset: session + `packaging/kiosk` lockdown, locked root,
  checked by `distro/test-iso.sh`.
- [x] Offline installer to disk: `muthur-install` on every image (BIOS and
  UEFI), checked end to end by `distro/test-install.sh` (BIOS path).
- Preset choice inside the installer; UEFI coverage in the install test.

## Phase 7: Release 0.2.0

- Version bump, changelog, release artifacts (AppImage, deb, Arch package).
