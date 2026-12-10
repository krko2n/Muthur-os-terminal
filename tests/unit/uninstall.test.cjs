// Runs the real uninstaller against a fake --prefix install inside a temporary
// HOME, so nothing outside that folder can be touched.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const { ROOT } = require('../helpers/load-ts.cjs');

test('uninstall.sh --prefix removes that install and leaves unrelated files alone', () => {
  const home = fs.mkdtempSync(path.join(os.tmpdir(), 'muthur-uninstall-'));
  const prefix = path.join(home, '.local');
  const bin = path.join(prefix, 'bin');
  const packs = path.join(prefix, 'share', 'muthur', 'packs', 'survival-pack');
  fs.mkdirSync(bin, { recursive: true });
  fs.mkdirSync(packs, { recursive: true });
  for (const cmd of ['muthur', 'muthur-bin', 'muthur-cli', 'muthur-ui', 'muthur-offline-pack', 'kys', 'other-tool']) {
    fs.writeFileSync(path.join(bin, cmd), '#!/bin/sh\n', { mode: 0o755 });
  }
  fs.writeFileSync(path.join(packs, 'manifest.json'), '{}');

  const result = spawnSync('bash', [path.join(ROOT, 'scripts/uninstall.sh'), '--prefix', prefix], {
    input: 'y\n',
    encoding: 'utf8',
    env: { PATH: process.env.PATH, HOME: home, MUTHUR_ALLOW_ROOT: '1' },
  });

  try {
    assert.equal(result.status, 0, result.stdout + result.stderr);
    for (const cmd of ['muthur', 'muthur-bin', 'muthur-cli', 'muthur-ui', 'muthur-offline-pack', 'kys']) {
      assert.equal(fs.existsSync(path.join(bin, cmd)), false, `${cmd} was left behind`);
    }
    assert.equal(fs.existsSync(path.join(prefix, 'share', 'muthur')), false, 'packs were left behind');
    assert.equal(fs.existsSync(path.join(bin, 'other-tool')), true, 'an unrelated command was removed');
    assert.doesNotMatch(result.stdout, /\/usr\/bin\/muthur-os-terminal/, 'custom prefix must not touch the system link');
  } finally {
    fs.rmSync(home, { recursive: true, force: true });
  }
});
