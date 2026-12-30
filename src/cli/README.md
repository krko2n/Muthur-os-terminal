# src/cli

Node.js version of the `muthur` commands. The native program in
`crates/muthur-cli` has replaced it: no package and no ISO ships this code any
more. `tests/unit/cli-parity.test.cjs` still keeps the two the same, so change
both or neither until it is removed.

## Ready to remove

Kept for now; nothing that is installed uses them:

- `src/cli/` (this folder) and `vite.cli.config.js`
- TypeScript only these commands import: `src/core/config.ts`,
  `src/core/doctor.ts`, `src/core/paths.ts`, `src/core/status.ts`,
  `src/core/wiki.ts`, `src/packages/` and `src/security/permissions.ts`
  (keep `src/security/command-risks.json`, the Rust programs use it)
- in `package.json`: the `bin` entry and the `build:cli` script
- their tests: `tests/unit/cli-commands.test.cjs`, `cli-parity.test.cjs`,
  `cli-runtime.test.cjs`, `tests/helpers/cli.cjs` (keep `buildRustCli`), and the
  tests that load the files above. Where a test checks shipped packs or rules,
  move that check to the Rust tests first.

This directory is for code that runs in pure terminal mode
without the GUI. It must not import React or GUI components.

Terminal-only mode must remain fully functional without
the Tauri desktop shell or any network connection.
