// muthur-install without a virtual machine, above all the choice of edition:
// runs the installer's own functions on a small copy of a live system in a temporary
// folder. distro/test-install.sh installs for real in QEMU.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const { ROOT } = require('../helpers/load-ts.cjs');

const INSTALLER = fs.readFileSync(path.join(ROOT, 'distro/profile/airootfs/usr/local/bin/muthur-install'), 'utf8');
const LOGIND = 'etc/systemd/logind.conf.d/muthur-kiosk.conf';
const SYSCTL = 'etc/sysctl.d/99-muthur-kiosk.conf';
const CONSOLE_UNIT = 'etc/systemd/system/getty@tty1.service.d/muthur-console.conf';
const CONSOLE_HOOK = 'etc/profile.d/zz-muthur-console.sh';
const DESKTOP_FILES = [
  'etc/greetd/config.toml',
  'etc/systemd/system/default.target',
  'etc/systemd/system/display-manager.service',
];

/** A live system started from the bare-core, session or kiosk image. */
function live(image) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'muthur-edition-'));
  const at = (file) => path.join(root, file);
  const write = (file, text) => {
    fs.mkdirSync(path.dirname(at(file)), { recursive: true });
    fs.writeFileSync(at(file), text);
  };
  write('etc/hostname', 'muthur\n');
  write(CONSOLE_UNIT, '[Service]\n');
  write(CONSOLE_HOOK, 'muthur shell\n');
  if (image !== 'bare-core') {
    write('usr/share/muthur/editions/desktop-packages', 'muthur-os-terminal-git\ncage\ngreetd\n');
    write('usr/share/muthur/editions/kiosk/muthur-kiosk.conf', 'NAutoVTs=0\n');
    write('usr/share/muthur/editions/kiosk/99-muthur-kiosk.conf', 'kernel.sysrq = 0\n');
    for (const file of DESKTOP_FILES) write(file, 'desktop\n');
  }
  if (image === 'kiosk') {
    write(LOGIND, 'NAutoVTs=0\n');
    write(SYSCTL, 'kernel.sysrq = 0\n');
  }

  // The functions, with the paths of the running system moved into the folder.
  const functions = ['say', 'die', 'image_has_desktop', 'booted_edition', 'choose_edition', 'copy_system', 'apply_edition']
    .map((name) => INSTALLER.match(new RegExp(`^${name}\\(\\) \\{(?:.*\\}$|[\\s\\S]*?^\\})`, 'm'))?.[0] ?? assert.fail(`${name} is gone`));
  const run = (script, { edition = '', yes = false, input = '' } = {}) => spawnSync('bash', ['-euo', 'pipefail', '-c', `
${functions.join('\n')}
EDITION="${edition}"; ASSUME_YES=${yes ? 1 : 0}
${script}`], { input, encoding: 'utf8', env: { PATH: process.env.PATH } });

  return {
    has: (file) => fs.existsSync(at(file)),
    /** The edition that would be installed, or the refusal. */
    choose(options) {
      const { status, stdout, stderr } = run(`EDITIONS="${root}/usr/share/muthur/editions"; KIOSK_LOGIND="${root}/${LOGIND}"
choose_edition; echo "=$EDITION"`, options);
      return status === 0 ? stdout.match(/=(\w+)\n$/)[1] : stderr.trim();
    },
    /** Applies the edition to this system as if it were the copy on the disk. */
    apply(edition, pacman = 'true') {
      const { status, stdout, stderr } = run(`TARGET="${root}"; DISK=/dev/vda; EDITIONS=/usr/share/muthur/editions
KIOSK_LOGIND=/${LOGIND}; KIOSK_SYSCTL=/${SYSCTL}
chroot() { echo "$*" >> "${root}/chroot.log"; ${pacman}; }
apply_edition`, { edition });
      const commands = fs.existsSync(at('chroot.log')) ? fs.readFileSync(at('chroot.log'), 'utf8').trim().split('\n') : [];
      return { status, output: stdout + stderr, commands: commands.map((line) => line.replace(`${root} `, '')) };
    },
    /** Copies the system with tars that end with these codes. */
    copy(read, write) {
      return run(`TARGET="${root}"; DISK=/dev/vda
tar() { case "$*" in *-cpf*) return ${read} ;; *) cat; return ${write} ;; esac; }
copy_system; echo copied`);
    },
    remove: () => fs.rmSync(root, { recursive: true, force: true }),
  };
}

function onImage(image, name, check) {
  test(`${image} image: ${name}`, () => {
    const system = live(image);
    try {
      check(system);
    } finally {
      system.remove();
    }
  });
}

for (const [image, booted] of [['bare-core', 'terminal'], ['session', 'desktop'], ['kiosk', 'kiosk']]) {
  onImage(image, `the booted edition is the default (${booted})`, (system) => {
    assert.equal(system.choose({ yes: true }), booted, 'unattended');
    assert.equal(system.choose({ input: '\n' }), booted, 'Enter');
  });
}

onImage('session', 'every edition can be chosen, by option or by answer', (system) => {
  for (const edition of ['terminal', 'desktop', 'kiosk']) {
    assert.equal(system.choose({ edition, yes: true }), edition);
    assert.equal(system.choose({ input: `${edition}\n` }), edition);
  }
  assert.equal(system.choose({ input: 'dekstop\nkiosk\n' }), 'kiosk', 'a typo asks again');
  assert.match(system.choose({ input: 'nonsense\n' }), /cancelled/, 'no answer must not install anything');
  assert.match(system.choose({ edition: 'server', yes: true }), /unknown edition: server/);
});

onImage('bare-core', 'a desktop is refused before anything is erased', (system) => {
  for (const edition of ['desktop', 'kiosk']) assert.match(system.choose({ edition, yes: true }), /no desktop on it.*session or kiosk image/);
  const erase = INSTALLER.indexOf('wipefs');
  assert.ok(INSTALLER.indexOf('\nchoose_edition\n') < erase, 'the disk is erased before the edition is known');
});

onImage('bare-core', 'a log written during the copy does not stop the installation, a real error does', (system) => {
  assert.match(system.copy(0, 0).stdout, /copied/);
  assert.match(system.copy(1, 0).stdout, /copied/, 'tar ends with 1 when a file changed while it was read');
  for (const [read, write] of [[2, 0], [0, 2], [1, 2], [0, 1]]) {
    const { status, stderr } = system.copy(read, write);
    assert.notEqual(status, 0, `tar ended with ${read} and ${write}`);
    assert.match(stderr, /could not copy the system.*\/dev\/vda is not complete/);
  }
});

onImage('session', 'terminal removes the desktop and everything that starts it', (system) => {
  const { status, commands } = system.apply('terminal');
  assert.equal(status, 0);
  assert.deepEqual(commands, ['pacman -Rns --noconfirm muthur-os-terminal-git cage greetd']);
  for (const file of [...DESKTOP_FILES, LOGIND, SYSCTL]) assert.equal(system.has(file), false, file);
  assert.ok(system.has('etc/hostname'));
});

onImage('session', 'a desktop that cannot be removed stops the installation and says why', (system) => {
  const { status, output } = system.apply('terminal', 'echo "error: failed to prepare transaction"; false');
  assert.notEqual(status, 0);
  assert.match(output, /failed to prepare transaction[\s\S]*could not remove the desktop.*\/dev\/vda is not complete/);
});

onImage('session', 'pacman notes do not worry the user when all is well', (system) => {
  const { status, output } = system.apply('terminal', 'echo "warning: database file for core does not exist" >&2');
  assert.equal(status, 0);
  assert.doesNotMatch(output, /warning/);
});

onImage('session', 'desktop keeps the desktop and adds no locks', (system) => {
  assert.deepEqual(system.apply('desktop').commands, []);
  for (const file of DESKTOP_FILES) assert.ok(system.has(file), file);
  assert.equal(system.has(LOGIND), false);
});

onImage('session', 'kiosk is the desktop with the locks', (system) => {
  assert.deepEqual(system.apply('kiosk').commands, []);
  for (const file of [...DESKTOP_FILES, LOGIND, SYSCTL]) assert.ok(system.has(file), file);
});

onImage('kiosk', 'desktop and terminal take the locks off', (system) => {
  system.apply('desktop');
  for (const file of [LOGIND, SYSCTL]) assert.equal(system.has(file), false, file);
  assert.ok(system.has('etc/greetd/config.toml'));
});

onImage('bare-core', 'terminal changes nothing', (system) => {
  assert.deepEqual(system.apply('terminal').commands, []);
  assert.ok(system.has('etc/hostname'));
});

for (const edition of ['terminal', 'desktop', 'kiosk']) {
  onImage('session', `the installer's own files do not stay on the disk (${edition})`, (system) => {
    system.apply(edition);
    assert.equal(system.has('usr/share/muthur/editions'), false);
  });
}

for (const image of ['session', 'kiosk']) {
  for (const edition of ['terminal', 'desktop', 'kiosk']) {
    onImage(image, `the ${edition} edition ${edition === 'terminal' ? 'opens' : 'does not open'} the text interface on the first screen`, (system) => {
      const { status, output } = system.apply(edition);
      assert.equal(status, 0, output);
      assert.equal(system.has(CONSOLE_UNIT), edition === 'terminal');
      assert.equal(system.has(CONSOLE_HOOK), edition === 'terminal');
    });
  }
}

onImage('bare-core', 'the installed system keeps the text interface on the first screen', (system) => {
  const { status, output } = system.apply('terminal');
  assert.equal(status, 0, output);
  assert.ok(system.has(CONSOLE_UNIT) && system.has(CONSOLE_HOOK));
});
