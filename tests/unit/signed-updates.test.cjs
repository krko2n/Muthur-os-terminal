// The parts of the signed updates that need no pacman: the scripts of the
// package muthur-keyring, and what muthur-update does with pacman's answers.
// distro/test-updates.sh has the signatures, with the real pacman.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const { ROOT } = require('../helpers/load-ts.cjs');

function folder(check) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'muthur-signed-'));
  const at = (file) => path.join(root, file);
  const write = (file, text, mode = 0o644) => {
    fs.mkdirSync(path.dirname(at(file)), { recursive: true });
    fs.writeFileSync(at(file), text, { mode });
  };
  const read = (file) => (fs.existsSync(at(file)) ? fs.readFileSync(at(file), 'utf8') : '');
  try {
    check({ root, at, write, read });
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
}

test('muthur-keyring adds its line to pacman.conf once, last, and takes it away again', () => folder(({ root, write, read }) => {
  const scripts = fs.readFileSync(path.join(ROOT, 'packaging/arch/muthur-keyring/muthur-keyring.install'), 'utf8');
  const run = (name) => assert.equal(spawnSync('bash', ['-c', `${scripts}\n${name}`], { cwd: root }).status, 0, name);
  const before = '[core]\nInclude = /etc/pacman.d/mirrorlist\n';
  const line = 'Include = /etc/pacman.d/muthur-repo.conf';
  write('etc/pacman.conf', before);
  write('usr/bin/pacman-key', '#!/bin/sh\necho "$*" >> keys\n', 0o755);
  run('post_install');
  assert.equal(read('keys'), '', 'no keyring of pacman yet: an ISO is being made');
  write('etc/pacman.d/gnupg/pubring.gpg', 'x');
  run('post_upgrade');
  assert.equal(read('keys'), '--populate muthur\n');
  assert.equal(read('etc/pacman.conf').split('\n').filter((l) => l === line).length, 1);
  assert.ok(read('etc/pacman.conf').trimEnd().endsWith(line), 'packages of Arch come first');
  run('pre_remove');
  assert.equal(read('etc/pacman.conf').trimEnd(), before.trimEnd());
  assert.deepEqual(fs.readdirSync(path.join(root, 'etc')).sort(), ['pacman.conf', 'pacman.d']);
}));

test('no private key is in the repository, and the update source insists on signatures', () => {
  const tracked = spawnSync('git', ['grep', '-lE', '^-----BEGIN PGP PRIVATE KEY'], { cwd: ROOT, encoding: 'utf8' });
  if (tracked.status !== 128) assert.equal(tracked.stdout, '');
  const pkgbuild = fs.readFileSync(path.join(ROOT, 'packaging/arch/muthur-keyring/PKGBUILD'), 'utf8');
  const levels = [...pkgbuild.matchAll(/^SigLevel = (.*)$/gm)].map((match) => match[1]);
  assert.deepEqual(levels, ['Required TrustedOnly']);
});

/** muthur-update with a pacman that has these packages, and may fail. */
function updater(check) {
  folder(({ at, write, read }) => {
    const installed = (packages) => write('installed', Object.entries(packages).map(([name, version]) => `Name            : ${name}\nVersion         : ${version}\nArchitecture    : ${name.startsWith('muthur') ? 'x86_64' : 'any'}\nDescription     : Name : not this\n\n`).join(''));
    write('bin/pacman', `#!/bin/bash
echo "$*" >> "${at('calls')}"
case "$1" in
  -Qi) cat "${at('installed')}" ;;
  -Q) grep -q "^Name *: $2$" "${at('installed')}" ;;
  -Qu) exit 1 ;;
  -U) case "$*" in *--downloadonly*) shift; while [ "$1" != --cachedir ]; do shift; done; touch "$2/x.pkg.tar.zst"; exit "$(cat "${at('fetch')}" 2>/dev/null || echo 0)" ;; esac ;;&
  -Qp) cat "${at('fetched')}" ;;
  -Su|-U) [ ! -f "${at('next')}" ] || cp "${at('next')}" "${at('installed')}"; exit "$(cat "${at('status')}" 2>/dev/null || echo 0)" ;;
esac`, 0o755);
    write('bin/pacman-conf', '#!/bin/sh\necho https://updates.invalid/muthur\n', 0o755);
    write('bin/id', '#!/bin/sh\necho 0\n', 0o755);
    const update = (...options) => {
      fs.rmSync(at('calls'), { force: true });
      const result = spawnSync('bash', [path.join(ROOT, 'packaging/bin/muthur-update'), ...options], {
        encoding: 'utf8', env: { PATH: `${at('bin')}:${process.env.PATH}`, MUTHUR_UPDATE_STATE: at('state'), MUTHUR_PACKAGE_CACHE: at('cache') },
      });
      return { ...result, calls: read('calls').trim().split('\n').filter((call) => !/^-Q/.test(call)) };
    };
    const next = (packages, status = 0) => {
      const now = read('installed');
      installed(packages);
      fs.renameSync(at('installed'), at('next'));
      write('installed', now);
      write('status', String(status));
    };
    check({ installed, next, update, write, at, undoable: () => update('--list').stdout.trim().split('\n').filter(Boolean).length });
  });
}

const OLD = { 'muthur-cli-git': '0.2.0.r1-1', zlib: '1:1.3-1', bash: '5.3-1' };

test('an update is noted and taken back: from the store, MUTHUR\'s repository and Arch\'s archive', () => updater(({ installed, next, update, write, at, undoable }) => {
  installed(OLD);
  next({ ...OLD, 'muthur-cli-git': '0.2.0.r2-1', zlib: '1:1.4-1', bash: '5.4-1', added: '1-1' });
  const { status, stdout, stderr } = update();
  assert.equal(status, 0, stderr);
  assert.match(stdout, /--undo/);
  assert.equal(undoable(), 1);

  write('cache/bash-5.3-1-any.pkg.tar.zst', '');
  write('cache/bash-5.3-1-any.pkg.tar.zst.sig', '');
  // Nobody signed this one: a bad mirror may have left it there.
  write('cache/zlib-1:1.3-1-any.pkg.tar.zst', '');
  write('fetched', 'zlib 1:1.3-1\nmuthur-cli-git 0.2.0.r1-1\nbash 5.3-1\n');
  next({ ...OLD, added: '1-1' });
  const back = update('--undo');
  assert.equal(back.status, 0, back.stderr);
  assert.deepEqual(back.calls[0].replace(/^-U .* --cachedir \S+ /, ''), `file://${at('cache/bash-5.3-1-any.pkg.tar.zst')} https://updates.invalid/muthur/muthur-cli-git-0.2.0.r1-1-x86_64.pkg.tar.zst https://archive.archlinux.org/packages/z/zlib/zlib-1%3A1.3-1-any.pkg.tar.zst`);
  assert.match(back.calls[1], /^-U file:\S+\/x\.pkg\.tar\.zst$/, 'checked again when it is installed');
  assert.deepEqual(fs.readdirSync(at('state')), [], 'nothing fetched is left');
  assert.equal(undoable(), 0);
  assert.match(update('--undo').stderr, /no update to take back/);
}));

test('an update that changes nothing, or is refused, leaves nothing to take back', () => updater(({ installed, next, update, undoable }) => {
  installed(OLD);
  next(OLD);
  assert.equal(update().status, 0);
  next(OLD, 1);
  const refused = update();
  assert.notEqual(refused.status, 0);
  assert.match(refused.stderr, /nothing was changed/);
  assert.equal(undoable(), 0);
}));

test('an update that stops half way can be taken back', () => updater(({ installed, next, update, undoable }) => {
  installed(OLD);
  next({ ...OLD, bash: '5.4-1' }, 1);
  const { status, stderr } = update();
  assert.notEqual(status, 0);
  assert.match(stderr, /stopped half way/);
  assert.equal(undoable(), 1);
}));

test('going back that fails says so and can be tried again', () => updater(({ installed, next, update, write, undoable }) => {
  installed(OLD);
  next({ ...OLD, bash: '5.4-1' });
  update();
  write('fetch', '1');
  assert.match(update('--undo').stderr, /could not get the old packages, nothing was changed/);
  write('fetch', '0');
  write('fetched', 'bash 4.0-1\n');
  const other = update('--undo');
  assert.match(other.stderr, /not the ones that were asked for, nothing was changed/);
  assert.equal(other.calls.length, 1, 'only fetched');
  write('fetched', 'bash 5.3-1\n');
  next({ ...OLD, bash: '5.4-1' }, 1);
  assert.match(update('--undo').stderr, /could not go back/);
  next({ ...OLD, bash: '5.4-1' });
  assert.match(update('--undo').stderr, /not everything was put back/);
  assert.equal(undoable(), 1);
}));
