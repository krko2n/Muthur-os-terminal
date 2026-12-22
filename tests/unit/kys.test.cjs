const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');

const script = path.join(__dirname, '../../packaging/bin/kys');

/** Runs kys with stand-ins for every power tool; returns what it called. */
function runWith(tools) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'muthur-kys-'));
  const log = path.join(dir, 'called');
  try {
    for (const tool of [...tools, 'sudo']) {
      fs.writeFileSync(path.join(dir, tool), `#!/bin/bash\necho "${tool} $*" >> "${log}"\n`, { mode: 0o755 });
    }
    fs.writeFileSync(path.join(dir, 'sleep'), '#!/bin/bash\n', { mode: 0o755 });
    fs.writeFileSync(path.join(dir, 'seq'), '#!/bin/bash\necho 1\n', { mode: 0o755 });
    // PATH holds nothing but the stand-ins, so no real tool can run.
    const result = spawnSync('/bin/bash', [script], { env: { PATH: dir }, encoding: 'utf8' });
    assert.equal(result.status, 0, result.stderr);
    return fs.readFileSync(log, 'utf8').trim();
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

test('kys uses systemctl, because loginctl of systemd cannot power off', () => {
  assert.equal(runWith(['systemctl', 'loginctl']), 'systemctl poweroff');
});

test('kys falls back to elogind, then to sudo', () => {
  assert.equal(runWith(['loginctl']), 'loginctl poweroff');
  assert.equal(runWith([]), 'sudo shutdown -h now');
});
