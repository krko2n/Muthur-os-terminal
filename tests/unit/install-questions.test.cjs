// What muthur-install asks before it touches a disk, run with stand-ins for the
// disks. distro/test-install.sh answers the same questions on a real system.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const { ROOT } = require('../helpers/load-ts.cjs');

const INSTALLER = fs.readFileSync(path.join(ROOT, 'distro/profile/airootfs/usr/local/bin/muthur-install'), 'utf8');
// Everything up to the options: functions and defaults, nothing that acts.
const FUNCTIONS = INSTALLER.slice(0, INSTALLER.indexOf('while [ "$#" -gt 0 ]; do\n    case "$1" in\n        --edition)'));

/** Runs `script` after the installer's functions; `input` is what is typed. */
function run(script, { input = '', yes = false } = {}) {
  const target = fs.mkdtempSync(path.join(os.tmpdir(), 'muthur-questions-'));
  fs.mkdirSync(path.join(target, 'etc/kmscon'), { recursive: true });
  fs.writeFileSync(path.join(target, 'etc/vconsole.conf'), 'FONT=Lat2-Terminus16\nKEYMAP=old\n');
  fs.writeFileSync(path.join(target, 'etc/kmscon/kmscon.conf'), 'font-engine=freetype\n');
  fs.writeFileSync(path.join(target, 'map'), 'us us pc105 - x\nsk-qwerty sk pc105 qwerty x\ncz cz,us pc105 - x\n');
  try {
    const result = spawnSync('bash', ['-c', `${FUNCTIONS}
ASSUME_YES=${yes ? 1 : 0}; TARGET="${target}"; XKB_MAP="${target}/map"
keymaps() { printf '%s\\n' cz sk-qwerty sk-qwertz uk us; }
timezones() { printf '%s\\n' UTC Europe/Bratislava Europe/Prague; }
getent() { case "$2" in root|tty) return 0 ;; *) return 2 ;; esac; }
chroot() { echo "chroot \${*:2}"; }
${script}`], { input, encoding: 'utf8', env: { PATH: process.env.PATH } });
    const read = (file) => fs.readFileSync(path.join(target, file), 'utf8');
    return { ...result, read: fs.existsSync(target) ? { vconsole: read('etc/vconsole.conf'), kmscon: read('etc/kmscon/kmscon.conf'), environment: fs.existsSync(path.join(target, 'etc/environment')) ? read('etc/environment') : '' } : {} };
  } finally {
    fs.rmSync(target, { recursive: true, force: true });
  }
}

// /dev/sda holds Windows, /dev/sdb is empty, /dev/sdc is mounted, /dev/sdd is
// too small, /dev/sde is the USB stick that was started from.
const DISKS = `
findmnt() { echo /dev/sde1; }
disk_problem() { case "$1" in
  /dev/sda|/dev/sdb) ;; /dev/sdc) echo "$1 is in use (/home)" ;; /dev/sdd) echo "$1 is smaller than 8 GiB" ;;
  /dev/sde) echo "$1 holds the live medium you booted from" ;; *) echo "$1 is not a block device" ;; esac; }
lsblk() { case "$*" in
  "-dnpro NAME,TYPE") printf '/dev/%s disk\\n' sda sdb sdc sdd sde zram0; echo "/dev/sr0 rom" ;;
  "-dno PATH,SIZE,TRAN,MODEL "*) echo "\${!#}   500G sata   Disk" ;;
  "-lnpo NAME,SIZE,TYPE /dev/sda") printf '/dev/sda 500G disk\\n/dev/sda1 499G part\\n' ;;
  "-lnpo NAME,SIZE,TYPE "*) echo "\${!#} 500G disk" ;;
  "-dno FSTYPE,LABEL /dev/sda1") echo "ntfs   Windows" ;;
  *) ;; esac; }
blkid() { return 2; }
`;

test('a choice: Enter takes the default, any case is understood, a part lists what contains it', () => {
  const zone = 'choose TIMEZONE "Time zone" UTC timezones; echo "=$TIMEZONE"';
  assert.match(run(zone, { input: '\n' }).stdout, /=UTC\n$/);
  assert.match(run(zone, { input: 'europe/BRATISLAVA\n' }).stdout, /=Europe\/Bratislava\n$/);
  const searched = run(zone, { input: 'europe\nmoon\nEurope/Prague\n' }).stdout;
  assert.match(searched, /Europe\/Bratislava\s+Europe\/Prague\n[\s\S]*Nothing contains "moon"[\s\S]*=Europe\/Prague\n$/);
  assert.match(run(zone, { yes: true }).stdout, /=UTC\n$/);
});

test('a choice given as an option is checked before anything happens', () => {
  assert.match(run('TIMEZONE=europe/prague; choose TIMEZONE "Time zone" UTC timezones; echo "=$TIMEZONE"').stdout, /=Europe\/Prague/);
  const wrong = run('TIMEZONE=Mars/Base; choose TIMEZONE "Time zone" UTC timezones; echo went on');
  assert.notEqual(wrong.status, 0);
  assert.match(wrong.stderr, /unknown time zone: Mars\/Base/);
  assert.doesNotMatch(wrong.stdout, /went on/);
});

test('what is on a disk is read from the disk, not from a list that may be behind', () => {
  // lsblk of DISKS knows no file system on /dev/sdb, as right after it was made.
  const blkid = 'blkid() { case "$*" in *TYPE*/dev/sdb) echo ext4 ;; *LABEL*/dev/sdb) echo HOLIDAYS ;; *) return 2 ;; esac; }';
  assert.equal(run(`${DISKS} ${blkid}; disk_contents /dev/sdb`).stdout, '     ext4 HOLIDAYS\n');
  assert.equal(run(`${DISKS} disk_contents /dev/sdb`).stdout, '     nothing that is recognised\n');
});

test('an end of input never counts as an answer', () => {
  for (const step of ['choose KEYMAP "Keyboard layout" us keymaps', 'choose_hostname', 'choose_user', `${DISKS} choose_disk`, `${DISKS} DISK=/dev/sda; confirm`]) {
    const { status, stderr } = run(`${step}; echo went on`);
    assert.notEqual(status, 0, step);
    assert.match(stderr, /cancelled/, step);
  }
});

test('names: what the system would refuse later is refused at once', () => {
  assert.match(run('choose_user; echo "=$NEW_USER"', { input: 'Ripley\nroot\nripley\nlong-enough\nlong-enough\n' }).stdout, /Small letters[\s\S]*uses the name root itself[\s\S]*=ripley\n$/);
  assert.match(run('NEW_USER=tty; PASSWORD=secret; choose_user').stderr, /the system uses the name tty itself/);
  assert.match(run('choose_hostname; echo "=$HOSTNAME_NEW"', { input: 'my computer\nnostromo\n' }).stdout, /Letters, digits[\s\S]*=nostromo\n$/);
  assert.match(run('choose_hostname; echo "=$HOSTNAME_NEW"', { input: '\n' }).stdout, /=muthur\n$/);
});

test('passwords: two that differ and one that is too short are asked again', () => {
  const { stdout, stderr } = run('NEW_USER=ripley; choose_user; echo "=$PASSWORD"', { input: 'first-one\nother\nabc\nabc\nnostromo\nnostromo\n' });
  assert.match(stdout, /not the same[\s\S]*At least 4[\s\S]*=nostromo\n$/, stderr);
});

test('with --yes nothing is asked: what is missing is an error', () => {
  assert.match(run('choose_user', { yes: true }).stderr, /--user is needed/);
  assert.match(run('NEW_USER=ripley; choose_user', { yes: true }).stderr, /--password-file is needed/);
  assert.match(run(`${DISKS} choose_disk`, { yes: true }).stderr, /--disk is needed/);
});

test('disks: what is on them is shown, and only a possible one can be chosen', () => {
  const { stdout } = run(`${DISKS} choose_disk; echo "=$DISK"`, { input: '3\n0\n/dev/sdc\nsde\n2\n' });
  assert.match(stdout, /1\) \/dev\/sda 500G sata Disk, now holding:\n\s+sda1 499G ntfs Windows\n\s+2\) \/dev\/sdb [^\n]*\n\s+nothing that is recognised/);
  for (const reason of ['/dev/sdc is in use (/home)', '/dev/sdd is smaller than 8 GiB', '/dev/sde holds the live medium']) assert.ok(stdout.includes(`not possible, ${reason}`), reason);
  assert.doesNotMatch(stdout, /zram|sr0/);
  assert.equal(stdout.match(/Please type one of the numbers/g).length, 4, 'no other answer is taken');
  assert.match(stdout, /=\/dev\/sdb\n$/);
  assert.match(run(`${DISKS} choose_disk; echo "=$DISK"`, { input: 'sda\n' }).stdout, /=\/dev\/sda\n$/);
  assert.match(run(`${DISKS} DISK=/dev/sde; choose_disk; echo went on`, { yes: true }).stderr, /live medium/);
});

test('the disk is only erased for the exact name, after a warning that says what is lost', () => {
  const ask = `${DISKS} EDITION=terminal; NEW_USER=ripley; DISK=/dev/sda; confirm; echo went on`;
  for (const answer of ['', 'y', 'yes', 'sda', '/dev/sdb', '/dev/sda1']) {
    const { status, stdout, stderr } = run(ask, { input: `${answer}\n` });
    assert.notEqual(status, 0, `"${answer}"`);
    assert.doesNotMatch(stdout, /went on/);
    assert.match(stderr, /nothing was changed/);
  }
  const { stdout } = run(ask, { input: '/dev/sda\n' });
  assert.match(stdout, /EVERYTHING ON \/dev\/sda WILL BE ERASED[\s\S]*ntfs Windows[\s\S]*went on/);
  assert.match(run(ask, { yes: true }).stdout, /WILL BE ERASED[\s\S]*went on/);
});

test('every question comes before the first change', () => {
  const erase = INSTALLER.indexOf('\nwipefs');
  assert.ok(erase > 0);
  for (const step of ['choose_edition', 'choose_hostname', 'choose_user', 'choose_disk', 'confirm']) {
    const call = INSTALLER.indexOf(`\n${step}\n`);
    assert.ok(call > 0 && call < erase, step);
  }
});

test('the keyboard is set for the console, kmscon and the desktop', () => {
  const choice = (keymap) => run(`KEYMAP=${keymap}; TIMEZONE=UTC; LOCALE=C.UTF-8; write_choices`);
  const qwerty = choice('sk-qwerty');
  assert.equal(qwerty.status, 0, qwerty.stderr);
  assert.equal(qwerty.read.vconsole, 'FONT=Lat2-Terminus16\nKEYMAP=sk-qwerty\n');
  assert.match(qwerty.read.kmscon, /xkb-layout=sk\nxkb-variant=qwerty\n$/);
  assert.equal(qwerty.read.environment, 'XKB_DEFAULT_LAYOUT=sk\nXKB_DEFAULT_VARIANT=qwerty\n');
  assert.equal(choice('cz').read.environment, 'XKB_DEFAULT_LAYOUT=cz\n', 'only the first of two layouts, no empty variant');
  for (const plain of ['us', 'sk-qwertz']) assert.equal(choice(plain).read.environment, '', `${plain}: nothing is made up`);
});

test('a language is prepared, the default needs nothing', () => {
  assert.match(run('KEYMAP=us; TIMEZONE=UTC; LOCALE=sk_SK.UTF-8; write_choices; cat "$TARGET/etc/locale.gen" "$TARGET/etc/locale.conf"').stdout, /sk_SK.UTF-8 UTF-8\nLANG=sk_SK.UTF-8\n$/);
  assert.doesNotMatch(run('KEYMAP=us; TIMEZONE=UTC; LOCALE=C.UTF-8; write_choices').stdout, /locale-gen/);
  assert.match(run('KEYMAP=us; TIMEZONE=UTC; LOCALE=sk_SK.UTF-8; chroot() { return 1; }; write_choices').stderr, /could not prepare the language/);
});
