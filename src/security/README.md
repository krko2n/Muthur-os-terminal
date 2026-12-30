# src/security

Security policies, command safety checks, and sandboxing logic.

Includes:
- Command allowlist/blocklist evaluation
- Input sanitization utilities
- Permission boundary enforcement

`command-risks.json` holds the rules for dangerous shell commands. The desktop
interface (commandSafety.ts) and the terminal program
(crates/muthur-core/src/command_safety.rs) both read it.

See also: commandSafety.ts in the parent src/ directory
(to be migrated here).
