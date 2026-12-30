// Builds and runs the two editions of the terminal commands: the Rust program
// (crates/muthur-cli) and the Node.js script it replaces (src/cli).
const { spawnSync } = require('node:child_process');
const fs = require('node:fs');
const path = require('node:path');

const ROOT = path.resolve(__dirname, '..', '..');

function build(command, args, options = {}) {
  const result = spawnSync(command, args, { cwd: ROOT, encoding: 'utf8', maxBuffer: 64 * 1024 * 1024, ...options });
  if (result.error || result.status !== 0) {
    throw new Error(`${command} ${args.join(' ')} failed:\n${result.error ?? ''}\n${result.stdout}\n${result.stderr}`);
  }
  return result.stdout;
}

/** Builds the Node.js commands into `outDir`, so test files do not share one. */
function buildNodeCli(outDir) {
  build(process.execPath, [
    '-r', './scripts/vite-no-cmd-netuse.cjs', './node_modules/vite/bin/vite.js', 'build',
    '--config', 'vite.cli.config.js', '--configLoader', 'native', '--logLevel', 'error', '--outDir', outDir,
  ]);
  return path.join(outDir, 'muthur.cjs');
}

/** Builds the Rust program with cargo and returns the path of the binary. */
function buildRustCli() {
  const messages = build('cargo', [
    'build', '--locked', '--manifest-path', 'src-tauri/Cargo.toml', '-p', 'muthur-cli', '--message-format', 'json',
  ]);
  const binary = messages
    .split('\n')
    .filter((line) => line.startsWith('{'))
    .map((line) => JSON.parse(line).executable)
    .filter(Boolean)
    .at(-1);
  if (!binary || !fs.existsSync(binary)) throw new Error('cargo built no muthur program');
  return binary;
}

module.exports = { ROOT, buildNodeCli, buildRustCli };
