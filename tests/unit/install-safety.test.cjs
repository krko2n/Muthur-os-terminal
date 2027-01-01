// What muthur-install does to make the installed system safe and updatable:
// runs its own functions on an empty stand-in for the new disk.
// distro/test-install.sh checks the same on a real installation in QEMU.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const { ROOT } = require('../helpers/load-ts.cjs');

const INSTALLER = fs.readFileSync(path.join(ROOT, 'distro/profile/airootfs/usr/local/bin/muthur-install'), 'utf8');

function fn(name) {
  return INSTALLER.match(new RegExp(`^${name}\\(\\) \\{(?:.*\\}$|[\\s\\S]*?^\\})`, 'm'))?.[0] ?? assert.fail(`${name} is gone`);
}

function onDisk(check) {
  const target = fs.mkdtempSync(path.join(os.tmpdir(), 'muthur-safety-'));
  const at = (file) => path.join(target, file);
  const write = (file) => {
    fs.mkdirSync(path.dirname(at(file)), { recursive: true });
    fs.writeFileSync(at(file), 'x\n');
  };
  const run = (name, before = '') => spawnSync('bash', ['-euo', 'pipefail', '-c', `
${fn('die')}
${fn(name)}
TARGET="${target}"; DISK=/dev/vda
${before}
${name}`], { encoding: 'utf8' });
  try {
    check({ at, write, run, has: (file) => fs.existsSync(at(file)) });
  } finally {
    fs.rmSync(target, { recursive: true, force: true });
  }
}

test('SSH started or enabled on the live system is off on the disk', () => onDisk(({ write, run, has }) => {
  const enabled = [
    'etc/systemd/system/multi-user.target.wants/sshd.service',
    'etc/systemd/system/sockets.target.wants/sshd.socket',
    'etc/ssh/ssh_host_ed25519_key',
    'etc/ssh/ssh_host_ed25519_key.pub',
  ];
  const kept = ['etc/ssh/sshd_config', 'etc/systemd/system/multi-user.target.wants/iwd.service'];
  for (const file of [...enabled, ...kept]) write(file);
  assert.equal(run('disable_ssh').status, 0);
  for (const file of enabled) assert.equal(has(file), false, file);
  for (const file of kept) assert.ok(has(file), file);
}));

test('a disk without SSH is left alone', () => onDisk(({ run }) => {
  assert.equal(run('disable_ssh').status, 0);
}));

test('the initramfs preset builds for booting the disk, not the ISO', () => onDisk(({ at, write, run }) => {
  write('etc/mkinitcpio.d/linux.preset');
  assert.equal(run('write_initramfs_preset').status, 0);
  const preset = spawnSync('bash', ['-euc', `. "${at('etc/mkinitcpio.d/linux.preset')}"
echo "$ALL_kver \${PRESETS[*]} $default_image \${default_config:-/etc/mkinitcpio.conf}"`], { encoding: 'utf8' });
  assert.equal(preset.stdout.trim(), '/boot/vmlinuz-linux default /boot/initramfs-linux.img /etc/mkinitcpio.conf');
}));

test('package keys are made on the new disk and no agent is left running', () => onDisk(({ at, write, run, has }) => {
  write('etc/pacman.d/gnupg/secring-of-the-live-system');
  const { status } = run('setup_package_keys', `chroot() { shift; echo "$*" >> "${at('commands')}"; }`);
  assert.equal(status, 0);
  assert.equal(has('etc/pacman.d/gnupg/secring-of-the-live-system'), false, 'keys of the live system were copied');
  assert.deepEqual(fs.readFileSync(at('commands'), 'utf8').trim().split('\n'), [
    'pacman-key --init',
    'pacman-key --populate archlinux',
    'gpgconf --homedir /etc/pacman.d/gnupg --kill all',
  ]);
}));

test('the keys of MUTHUR are set up where the image has them', () => onDisk(({ at, write, run }) => {
  write('usr/share/pacman/keyrings/muthur.gpg');
  assert.equal(run('setup_package_keys', `chroot() { shift; echo "$*" >> "${at('commands')}"; }`).status, 0);
  assert.match(fs.readFileSync(at('commands'), 'utf8'), /^pacman-key --populate archlinux muthur$/m);
}));

test('package keys that cannot be made stop the installation and say why', () => onDisk(({ run }) => {
  for (const step of ['--init', '--populate']) {
    const { status, stderr } = run('setup_package_keys', `chroot() { case "$*" in *${step}*) echo "gpg: no entropy"; return 1 ;; esac; }`);
    assert.notEqual(status, 0, step);
    assert.match(stderr, /gpg: no entropy[\s\S]*could not set up the package keys.*\/dev\/vda is not complete/);
  }
}));
