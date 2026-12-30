// The make commands: they used to call scripts that do not exist, and
// `make install` left the terminal commands out.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const { ROOT } = require('../helpers/load-ts.cjs');

const make = (...args) => spawnSync('make', args, { cwd: ROOT, encoding: 'utf8' });

test('make version shows the version', () => {
  const { status, stdout, stderr } = make('version');
  assert.equal(status, 0, stderr);
  assert.ok(stdout.includes(JSON.parse(fs.readFileSync(path.join(ROOT, 'package.json'), 'utf8')).version), stdout);
});

test('every make command calls scripts that are in the repository', () => {
  const targets = fs.readFileSync(path.join(ROOT, 'Makefile'), 'utf8').match(/^\.PHONY: (.*)$/m)[1].split(' ');
  const tracked = new Set(spawnSync('git', ['ls-files', 'scripts'], { cwd: ROOT, encoding: 'utf8' }).stdout.split('\n'));
  for (const target of targets) {
    const { status, stdout, stderr } = make('-n', target);
    assert.equal(status, 0, `${target}: ${stderr}`);
    for (const [script] of stdout.matchAll(/scripts\/[\w.-]+/g)) assert.ok(tracked.has(script), `make ${target} calls ${script}`);
  }
});

// install.sh is run for real by hand and in CI; here its own functions put
// stand-ins for the built programs into a temporary folder.
test('the installer puts the terminal commands next to the app', () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'muthur-install-'));
  const at = (...parts) => path.join(root, ...parts);
  try {
    for (const dir of ['packaging', 'packs', 'games', 'examples']) fs.cpSync(path.join(ROOT, dir), at('repo', dir), { recursive: true });
    fs.mkdirSync(at('repo/scripts'));
    fs.copyFileSync(path.join(ROOT, 'scripts/muthur-offline-pack.sh'), at('repo/scripts/muthur-offline-pack.sh'));
    fs.mkdirSync(at('repo/src-tauri/target/release'), { recursive: true });
    for (const [name, text] of [['muthur-os-terminal', 'app'], ['muthur', 'terminal']]) {
      fs.writeFileSync(at('repo/src-tauri/target/release', name), `#!/bin/sh\necho "${text}: $*"\n`, { mode: 0o755 });
    }
    // Everything but the last line, which starts the installation.
    const script = fs.readFileSync(path.join(ROOT, 'scripts/install.sh'), 'utf8').replace(/\nmain\s*$/, '\n');
    fs.writeFileSync(at('repo/scripts/install.sh'), `${script}\nSCRIPT_DIR="${at('repo')}"\ninstall_assets\nverify_installation\n`);
    const { status, stdout, stderr } = spawnSync('bash', [at('repo/scripts/install.sh'), '--quiet', '--no-deps', '--prefix', at('prefix')], {
      encoding: 'utf8', env: { PATH: process.env.PATH, HOME: root, MUTHUR_ALLOW_ROOT: '1' },
    });
    assert.equal(status, 0, stdout + stderr);
    const run = (...args) => spawnSync(at('prefix/bin/muthur'), args, { encoding: 'utf8', env: { PATH: process.env.PATH, HOME: root } }).stdout;
    assert.equal(run('wiki', 'water'), 'terminal: wiki water\n');
    assert.match(fs.readFileSync(at('prefix/bin/muthur-bin'), 'utf8'), /app/);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});
