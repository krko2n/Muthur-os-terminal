# src/cli

Node.js version of the `muthur` commands. The native program in
`crates/muthur-cli` replaces it; it stays until the packages and the live ISO
have switched. `tests/unit/cli-parity.test.cjs` keeps the two the same, so
change both or neither.

This directory is for code that runs in pure terminal mode
without the GUI. It must not import React or GUI components.

Terminal-only mode must remain fully functional without
the Tauri desktop shell or any network connection.
