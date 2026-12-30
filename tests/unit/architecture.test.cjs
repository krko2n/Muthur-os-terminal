// Enforces MUTHUR_STANDARDS.md boundaries: terminal-only code must not depend
// on the GUI, Tauri, or the network, and the CLI must not grow its own logic.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { ROOT } = require('../helpers/load-ts.cjs');

function tsFiles(relDir) {
  const dir = path.join(ROOT, relDir);
  return fs.readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const rel = path.join(relDir, entry.name);
    if (entry.isDirectory()) return tsFiles(rel);
    return /\.tsx?$/.test(entry.name) ? [rel] : [];
  });
}

function imports(rel) {
  const src = fs.readFileSync(path.join(ROOT, rel), 'utf8');
  return [...src.matchAll(/^\s*import[^'"]*['"]([^'"]+)['"]/gm)].map((m) => m[1]);
}

const TERMINAL_SAFE_DIRS = ['src/core', 'src/cli', 'src/security', 'src/packages'];
const GUI_ONLY = [/^react/, /^@tauri-apps\//, /^three/, /^@react-three\//, /^@xterm\//, /components\//, /hooks\//];

test('terminal-safe modules never import GUI, Tauri, or rendering libraries', () => {
  for (const dir of TERMINAL_SAFE_DIRS) {
    for (const file of tsFiles(dir)) {
      for (const spec of imports(file)) {
        assert.ok(!GUI_ONLY.some((re) => re.test(spec)), `${file} imports GUI-only '${spec}'`);
      }
    }
  }
});

test('terminal-safe modules make no network calls', () => {
  for (const dir of TERMINAL_SAFE_DIRS) {
    for (const file of tsFiles(dir)) {
      const src = fs.readFileSync(path.join(ROOT, file), 'utf8');
      assert.doesNotMatch(src, /\bfetch\(|XMLHttpRequest|node:https?\b|WebSocket/, `${file} makes network calls`);
    }
  }
});

test('src/core/metrics.ts is pure: usable from both the GUI webview and the CLI', () => {
  assert.deepEqual(imports('src/core/metrics.ts'), []);
});

test('CLI command handlers delegate to shared services instead of touching fs/os directly', () => {
  for (const file of tsFiles('src/cli/commands')) {
    for (const spec of imports(file)) {
      assert.ok(!/^node:(fs|os|child_process)$/.test(spec), `${file} imports ${spec}; move that logic into src/core`);
    }
  }
});

// ---- Rust -------------------------------------------------------------------

/** Every crate that `name` pulls in, directly or not, from Cargo.lock. */
function crateTree(name) {
  const lock = fs.readFileSync(path.join(ROOT, 'src-tauri/Cargo.lock'), 'utf8');
  const dependencies = new Map();
  for (const block of lock.split('[[package]]').slice(1)) {
    const crate = block.match(/^name = "([^"]+)"/m)[1];
    const list = block.match(/^dependencies = \[([^\]]*)\]/m)?.[1] ?? '';
    const found = [...list.matchAll(/"([^" ]+)/g)].map((m) => m[1]);
    dependencies.set(crate, [...(dependencies.get(crate) ?? []), ...found]);
  }
  const seen = new Set([name]);
  for (const crate of seen) for (const next of dependencies.get(crate) ?? []) seen.add(next);
  return seen;
}

const GRAPHICAL = /^(tauri|wry|tao|muda|winit|gtk|gdk|webkit|javascriptcore|soup|cairo|pango|x11|wayland|softbuffer|egui|iced)/;

test('the shared core, the text interface and the terminal program contain no graphical library', () => {
  for (const crate of ['muthur-core', 'muthur-tui', 'muthur-cli']) {
    const tree = crateTree(crate);
    assert.ok(tree.size > 20, `${crate} was not read from Cargo.lock`);
    assert.deepEqual([...tree].filter((name) => GRAPHICAL.test(name)), [], crate);
  }
  assert.ok([...crateTree('muthur-os-terminal')].some((name) => GRAPHICAL.test(name)), 'the check recognises a desktop app');
});

test('the desktop app keeps no backend of its own', () => {
  const files = fs.readdirSync(path.join(ROOT, 'src-tauri/src')).sort();
  assert.deepEqual(files, ['commands.rs', 'main.rs', 'render_profile.rs'], 'new backend code belongs in crates/muthur-core');
});
