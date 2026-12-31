// The installer only builds with a Node.js that can run the build tool.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const { ROOT } = require('../helpers/load-ts.cjs');

const script = fs.readFileSync(path.join(ROOT, 'scripts/install.sh'), 'utf8');
const check = script.match(/^node_is_new_enough\(\) \{$[\s\S]*?^\}$/m)[0];

function accepts(version) {
  const bin = fs.mkdtempSync(path.join(os.tmpdir(), 'muthur-node-'));
  try {
    fs.writeFileSync(path.join(bin, 'node'), `#!/bin/sh\necho ${version}\n`, { mode: 0o755 });
    const run = spawnSync('bash', ['-c', `set -euo pipefail\n${check}\nnode_is_new_enough`], {
      env: { PATH: `${bin}:/usr/bin:/bin` },
      encoding: 'utf8',
    });
    assert.equal(run.stderr, '');
    return run.status === 0;
  } finally {
    fs.rmSync(bin, { recursive: true, force: true });
  }
}

test('the installer replaces a Node.js that is too old for the build', () => {
  // Debian 12 and Ubuntu 24.04 ship Node.js 18.
  for (const version of ['v12.22.9', 'v18.19.1', 'v20.18.0', 'v21.7.0', 'v22.11.0']) {
    assert.equal(accepts(version), false, version);
  }
  for (const version of ['v20.19.0', 'v22.12.0', 'v24.3.0', 'v26.0.0']) {
    assert.equal(accepts(version), true, version);
  }
});

test('the installer and package.json agree on the oldest Node.js', () => {
  assert.equal(require(path.join(ROOT, 'package.json')).engines.node, '^20.19.0 || >=22.12.0');
  assert.equal(require(path.join(ROOT, 'node_modules/vite/package.json')).engines.node, '^20.19.0 || >=22.12.0');
});
