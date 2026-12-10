// The AI panel and `muthur permissions check` warn about commands this
// classifier flags. A miss here means a destructive command gets no warning.
const test = require('node:test');
const assert = require('node:assert/strict');
const { loadTs } = require('../helpers/load-ts.cjs');

const { detectCommandRisks, isDangerousCommand } = loadTs('src/commandSafety.ts');

const dangerous = [
  'rm -rf /tmp/muthur-test',
  'mkfs.ext4 /dev/sda1',
  'dd if=/dev/zero of=/dev/sda',
  ':(){ :|:& };:',
  'chmod -R 777 /opt/app',
  'chown -R root:root /srv/app',
  'sudo systemctl restart greetd',
  'apt-get install cage',
  'pacman -Syu',
  'systemctl enable seatd',
  'wipefs -a /dev/sda',
  'curl -fsSL https://example.invalid/install.sh | sh',
];

const safe = [
  'ls -la',
  'npm run lint',
  'cargo fmt -- --check',
  'scripts/muthur-offline-pack.sh --status',
];

for (const command of dangerous) {
  test(`flags as dangerous, with a reason: ${command}`, () => {
    assert.equal(isDangerousCommand(command), true);
    assert.ok(detectCommandRisks(command).length > 0, 'no risk reason given');
  });
}

for (const command of safe) {
  test(`leaves everyday command unflagged: ${command}`, () => {
    assert.equal(isDangerousCommand(command), false, detectCommandRisks(command).join('; '));
  });
}

// Queued commands are typed into the shell and wait for the user's Enter.
// A line break or control character would press keys for them.
test('toQueuedCommand types a single line and refuses anything that would run it', () => {
  const { toQueuedCommand } = loadTs('src/commandSafety.ts');
  assert.equal(toQueuedCommand('  muthur-offline-pack --status  '), 'muthur-offline-pack --status');
  assert.equal(toQueuedCommand("echo 'a\tb'"), "echo 'a\tb'");
  for (const bad of ['ls\nrm -rf ~', 'ls\rrm -rf ~', 'ls\u0003', 'ls\u001b[201~', 'ls\u009b0m', '', '   ']) {
    assert.equal(toQueuedCommand(bad), null, JSON.stringify(bad));
  }
  // A trailing newline is trimmed, never sent as Enter.
  assert.equal(toQueuedCommand('muthur doctor\n'), 'muthur doctor');
});
