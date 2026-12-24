// The 'muthur' command that install.sh installs, run for real with stand-ins
// for the compositor, the app and sudo.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const { ROOT } = require('../helpers/load-ts.cjs');

// Only these system tools exist for the launcher, whatever this machine has.
const TOOLS = ['basename', 'cat', 'date', 'dirname', 'grep', 'id', 'ls', 'mkdir', 'readlink', 'sleep'];

function withLauncher(check, extra = {}) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'muthur-launcher-'));
  const log = path.join(root, 'calls.log');
  const command = (name, text) => fs.writeFileSync(path.join(root, 'bin', name), `#!/bin/sh\n${text}\n`, { mode: 0o755 });
  fs.mkdirSync(path.join(root, 'bin'));
  fs.copyFileSync(path.join(ROOT, 'packaging/muthur-launcher'), path.join(root, 'bin/muthur'));
  for (const name of ['cage', 'muthur-bin', 'muthur-cli', 'sudo']) command(name, `echo "${name}\${*:+ $*}" >> "${log}"`);
  for (const [name, text] of Object.entries(extra)) command(name, text);
  fs.mkdirSync(path.join(root, 'system'));
  for (const tool of TOOLS) fs.symlinkSync(`/bin/${tool}`, path.join(root, 'system', tool));
  try {
    check((args, env = {}) => {
      fs.rmSync(log, { force: true });
      const { status, stdout, stderr } = spawnSync(path.join(root, 'bin/muthur'), args, {
        encoding: 'utf8',
        env: { PATH: `${root}/bin:${root}/system`, HOME: root, USER: 'tester', XDG_RUNTIME_DIR: root, ...env },
      });
      const calls = fs.existsSync(log) ? fs.readFileSync(log, 'utf8').trim().split('\n') : [];
      return { status, calls, output: stdout + stderr };
    });
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
}

test('from a text console MUTHUR starts in cage, without sudo, extra groups or services', () => {
  withLauncher((muthur) => {
    const { status, calls, output } = muthur([]);
    assert.deepEqual(calls, ['cage -- muthur-bin'], output);
    assert.equal(status, 0, output);
  });
});

test('on Debian the launcher asks for Xwayland, which cage needs there, before it starts', () => {
  withLauncher((muthur) => {
    const { status, calls, output } = muthur([]);
    assert.equal(status, 1);
    assert.deepEqual(calls, [], 'nothing may be installed without a yes');
    assert.match(output, /missing dependencies: xwayland/);
  }, { 'apt-get': '' });
  withLauncher((muthur) => assert.deepEqual(muthur([]).calls, ['cage -- muthur-bin']), { 'apt-get': '', Xwayland: '' });
});

test('on a desktop the app opens directly', () => {
  withLauncher((muthur) => {
    assert.deepEqual(muthur([], { DISPLAY: ':0' }).calls, ['muthur-bin']);
    assert.deepEqual(muthur([], { WAYLAND_DISPLAY: 'wayland-0' }).calls, ['muthur-bin']);
  });
});

test('a command goes to the terminal CLI, on a desktop too', () => {
  withLauncher((muthur) => {
    assert.deepEqual(muthur(['status']).calls, ['muthur-cli status']);
    assert.deepEqual(muthur(['wiki', 'search', 'water'], { DISPLAY: ':0' }).calls, ['muthur-cli wiki search water']);
  });
});
