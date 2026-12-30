// What the first screen of a text system runs: distro/profile's console,
// console-login and profile hook, run for real with stand-ins for kmscon,
// agetty, login and muthur. distro/test-iso.sh and test-install.sh check the
// same on the built system in QEMU.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const { ROOT } = require('../helpers/load-ts.cjs');

const OVERLAY = path.join(ROOT, 'distro/profile/airootfs');
const source = (file) => fs.readFileSync(path.join(OVERLAY, file), 'utf8');

function folder(check) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'muthur-screen-'));
  const at = (file) => path.join(root, file);
  const write = (file, text, mode = 0o644) => {
    fs.mkdirSync(path.dirname(at(file)), { recursive: true });
    fs.writeFileSync(at(file), text, { mode });
  };
  const stub = (file, body) => write(file, `#!/bin/sh\n${body}\n`, 0o755);
  const read = (file) => (fs.existsSync(at(file)) ? fs.readFileSync(at(file), 'utf8') : '');
  try {
    check({ root, at, write, stub, read });
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
}

/** Runs the console script once. kmscon ends with `kmsconStatus`; null: not installed. */
function console_({ kmsconStatus = 1, cmdline = 'quiet', live = false, graphics = true, gaveUp = false }, check) {
  folder(({ root, at, write, stub, read }) => {
    write('cmdline', `${cmdline}\n`);
    if (live) write('live-autologin', 'root\n');
    if (graphics) write('dri/card0', '');
    if (gaveUp) write('gave-up', '');
    if (kmsconStatus !== null) stub('bin/kmscon', `echo "kmscon $*" >> "${at('calls')}"; exit ${kmsconStatus}`);
    stub('bin/agetty', `echo "agetty $*" >> "${at('calls')}"`);
    stub('bin/sleep', ':');
    for (const tool of ['cat', 'seq']) fs.symlinkSync(`/usr/bin/${tool}`, at(`bin/${tool}`));
    const script = source('usr/local/lib/muthur/console')
      .replaceAll('/usr/bin/agetty', at('bin/agetty'))
      .replaceAll('/usr/local/lib/muthur/console-login', 'LOGIN')
      .replaceAll('/run/muthur-plain-console', at('gave-up'))
      .replaceAll('/etc/muthur/live-autologin', at('live-autologin'))
      .replaceAll('/proc/cmdline', at('cmdline'))
      .replaceAll('/dev/dri/', `${at('dri')}/`);
    const result = spawnSync('/bin/bash', ['-c', script, 'console', 'tty1'], { encoding: 'utf8', env: { PATH: at('bin'), TERM: 'linux' } });
    assert.equal(result.status, 0, result.stderr);
    check({ calls: read('calls').trim().split('\n').filter(Boolean), output: result.stdout, gaveUp: fs.existsSync(at('gave-up')) });
  });
}

test('live media: kmscon on the screen given, with the live user logged in', () => {
  console_({ live: true }, ({ calls }) => {
    assert.match(calls[0], /^kmscon --vt=tty1 .*--login -- \S*agetty .*--autologin root --login-program LOGIN - kmscon$/);
  });
});

test('an installed system asks for the password, in kmscon and on the plain console', () => {
  for (const options of [{}, { gaveUp: true }]) {
    console_(options, ({ calls }) => {
      assert.equal(calls.length, 1);
      assert.doesNotMatch(calls[0], /autologin/);
    });
  }
});

test('when kmscon fails the script ends, so that systemd resets the screen before the next run', () => {
  console_({ kmsconStatus: 139 }, ({ calls, output, gaveUp }) => {
    assert.deepEqual(calls.map((call) => call.split(' ')[0]), ['kmscon'], 'no login on a screen kmscon left behind');
    assert.match(output, /kmscon ended \(status 139\)/);
    assert.ok(gaveUp);
  });
});

test('the next run, and every later one in this boot, logs in on the plain console', () => {
  console_({ gaveUp: true, live: true }, ({ calls }) => {
    assert.equal(calls.length, 1);
    assert.match(calls[0], /^agetty .*--autologin root --login-program LOGIN - linux$/);
  });
});

test('no kmscon, no graphics device or muthur.console=plain: straight to the plain console', () => {
  for (const options of [{ kmsconStatus: null }, { graphics: false }, { cmdline: 'quiet muthur.console=plain' }]) {
    console_(options, ({ calls }) => {
      assert.equal(calls.length, 1, JSON.stringify(options));
      assert.match(calls[0], /^agetty .*--login-program LOGIN - linux$/);
    });
  }
});

test('the login is marked, keeps the screen colours and seat, and drops the rest', () => {
  folder(({ at, stub, read }) => {
    stub('bin/login', `echo "$*" > "${at('args')}"; /usr/bin/env > "${at('env')}"`);
    const script = source('usr/local/lib/muthur/console-login').replace('/usr/bin/login', at('bin/login'));
    const result = spawnSync('/bin/sh', ['-c', script, 'console-login', '--', 'ripley'], {
      encoding: 'utf8', env: { TERM: 'kmscon', COLORTERM: 'truecolor', HOME: '/wrong', SECRET: 'x' },
    });
    assert.equal(result.status, 0, result.stderr);
    assert.equal(read('args').trim(), '-p -- ripley');
    const env = Object.fromEntries(read('env').trim().split('\n').map((line) => line.split(/=(.*)/s).slice(0, 2)));
    assert.deepEqual(
      { TERM: env.TERM, COLORTERM: env.COLORTERM, MUTHUR_CONSOLE: env.MUTHUR_CONSOLE, XDG_SEAT: env.XDG_SEAT, XDG_VTNR: env.XDG_VTNR },
      { TERM: 'kmscon', COLORTERM: 'truecolor', MUTHUR_CONSOLE: '1', XDG_SEAT: 'seat0', XDG_VTNR: '1' },
    );
    // login keeps a HOME it is given, so it must not be given one.
    assert.equal(env.HOME, undefined);
    assert.equal(env.SECRET, undefined);
  });
});

/** Sources the profile hook in an interactive shell on a pseudo-terminal. */
function login({ marked = true, interfaceStatus = 0, muthur = true }, check) {
  folder(({ at, write, stub, read }) => {
    if (muthur) stub('bin/muthur', `echo "muthur $* marker=\${MUTHUR_CONSOLE:-none}" >> "${at('calls')}"; exit ${interfaceStatus}`);
    write('hook.sh', source('etc/profile.d/zz-muthur-console.sh'));
    const command = `. ${at('hook.sh')}; echo "shell-is-up marker=\${MUTHUR_CONSOLE:-none}"`;
    const env = { PATH: `${at('bin')}:/usr/bin:/bin`, ...(marked ? { MUTHUR_CONSOLE: '1' } : {}) };
    // script(1) gives the shell a terminal, as a login has.
    const result = spawnSync('script', ['-qec', `bash --norc --noprofile -ic '${command}'`, '/dev/null'], { encoding: 'utf8', env, input: '' });
    check({ output: result.stdout, calls: read('calls').trim().split('\n').filter(Boolean) });
  });
}

test('on the first screen the interface opens once, and its shells are not marked', () => {
  login({}, ({ calls, output }) => {
    assert.deepEqual(calls, ['muthur shell marker=none'], output);
    assert.match(output, /MUTHUR is closed/);
    assert.match(output, /shell-is-up marker=none/);
  });
});

test('every other login is left alone', () => {
  login({ marked: false }, ({ calls, output }) => {
    assert.deepEqual(calls, []);
    assert.match(output, /shell-is-up/);
  });
});

test('an interface that fails or is missing leaves a shell and says so, once', () => {
  for (const options of [{ interfaceStatus: 101 }, { interfaceStatus: 139 }, { muthur: false }]) {
    login(options, ({ calls, output }) => {
      assert.ok(calls.length <= 1);
      assert.match(output, new RegExp(`stopped with an error \\(status ${options.interfaceStatus ?? 127}\\)`));
      assert.match(output, /shell-is-up/);
    });
  }
});
