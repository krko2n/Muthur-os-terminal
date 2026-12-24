// Uninstalling must leave a machine that boots into something that exists.
//
// Runs the installer's own boot setup, the real muthur-ui and the real
// uninstaller on a copy of the file system layout in a temporary folder.
// systemctl and sudo are stand-ins, so the machine itself is never touched.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const { ROOT } = require('../helpers/load-ts.cjs');

// What the greetd package installs (Arch, 0.10.3).
const PACKAGE_DEFAULT = '[terminal]\nvt = 1\n\n[default_session]\ncommand = "agreety --cmd /bin/sh"\nuser = "greeter"\n';
const OWN_GREETER = '[terminal]\nvt = 1\n\n[default_session]\ncommand = "tuigreet --cmd sway"\nuser = "greeter"\n';

function machine({ greetdRunning, greetdScreen = 1 }) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'muthur-boot-'));
  const at = (...parts) => path.join(root, ...parts);
  const write = (file, text, mode = 0o644) => {
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.writeFileSync(file, text, { mode });
  };
  const command = (file, text = '') => write(file, `#!/bin/sh\n${text}\n`, 0o755);

  // Moves every system path in the code that will run into the temporary folder.
  const source = (file) => fs.readFileSync(path.join(ROOT, file), 'utf8');
  const relocate = (code) => {
    const text = code
      .replaceAll(/(?<![\w.$}])\/(etc\/greetd|usr\/local|usr\/bin|usr\/share\/wayland-sessions)(?![\w-])/g, `${root}/$1`);
    const left = text.match(/^\s*(?:local )?\w+="?\/(?:etc|usr)\/.*$/gm) ?? [];
    assert.deepEqual(left, [], 'a script still points outside the test folder');
    return text;
  };

  const config = at('etc/greetd/config.toml');
  const home = at('home');
  const autostart = path.join(home, '.config/autostart/muthur-autostart.desktop');
  for (const tool of ['greetd', 'agreety', 'cage']) command(at('tools', tool));
  command(at('tools/sudo'), 'exec "$@"');
  command(at('tools/systemctl'), `
if [ "$1" = is-active ]; then
  for unit in "$@"; do :; done
  [ "$unit" = greetd ] && exit ${greetdRunning ? 0 : 1}
  exit 1
fi
case "$1" in cat) echo "Conflicts=getty@tty${greetdScreen}.service"; exit ;; is-enabled) exec test -e "${root}/seatd-enabled" ;; is-failed) exec test -e "${root}/seatd-failed" ;; esac
echo "$@" >> "${root}/systemctl.log"`);
  write(at('uninstall.sh'), relocate(source('scripts/uninstall.sh')));
  const bootSetup = source('scripts/install.sh').match(/^(greetd_greeter_user|greetd_vt|enable_greetd_boot|retire_failed_seatd)\(\) \{[\s\S]*?^\}/gm);
  assert.equal(bootSetup.length, 4, 'the boot setup was not found in install.sh');

  const run = (args) => spawnSync('bash', args, {
    input: 'y',
    encoding: 'utf8',
    env: { PATH: `${at('tools')}:/usr/bin:/bin`, HOME: home, USER: 'tester', MUTHUR_ALLOW_ROOT: '1' },
  });

  return {
    at,
    write,
    config,
    greetd: () => (fs.existsSync(config) ? fs.readFileSync(config, 'utf8') : null),
    backupLeft: () => fs.existsSync(`${config}.muthur-backup`),
    autostartLeft: () => fs.existsSync(autostart),
    enabled: () => fs.readFileSync(at('systemctl.log'), 'utf8').match(/^enable .*$/gm),
    disabled: () => fs.readFileSync(at('systemctl.log'), 'utf8').split('\n')
      .filter((line) => line.startsWith('disable ')).map((line) => line.slice(8)),
    /** What installers before 0.2.0 did, and what systemd 263 made of it. */
    seatdFromOlderInstall({ failed = false } = {}) {
      write(at('seatd-enabled'), '');
      if (failed) write(at('seatd-failed'), '');
    },
    install() {
      command(at('usr/bin/muthur-session'));
      for (const name of ['muthur', 'muthur-bin', 'kys']) command(at('usr/local/bin', name));
      write(at('usr/local/bin/muthur-ui'), relocate(source('packaging/bin/muthur-ui')), 0o755);
      write(autostart, '[Desktop Entry]\n');
      const { status, stderr } = run(['-ec', `
SYSTEM_BIN="${at('usr/bin')}"; SESSION_DIR="${at('usr/share/wayland-sessions')}"
info() { :; }; warn() { echo "$*" >&2; exit 1; }
confirm_privileged_operation() { return 0; }
maybe_sudo() { sudo "$@"; }
${relocate(bootSetup.join('\n'))}
retire_failed_seatd
enable_greetd_boot`]);
      assert.equal(status, 0, stderr);
      assert.match(this.greetd(), /muthur-session/, 'the installer did not set up greetd');
    },
    uninstall(...args) {
      const { status, stdout, stderr } = run([at('uninstall.sh'), ...args]);
      assert.equal(status, 0, stdout + stderr);
      return stdout;
    },
    remove: () => fs.rmSync(root, { recursive: true, force: true }),
  };
}

// muthur-ui only looks after greetd while it runs, so both states count.
function onMachine(name, check) {
  for (const greetdRunning of [false, true]) {
    test(`${name} (greetd ${greetdRunning ? 'running' : 'stopped'})`, () => {
      const pc = machine({ greetdRunning });
      try {
        check(pc);
      } finally {
        pc.remove();
      }
    });
  }
}

onMachine('greetd that was installed for MUTHUR is switched off again', (pc) => {
  pc.write(pc.config, PACKAGE_DEFAULT);
  pc.install();
  const output = pc.uninstall();
  assert.equal(pc.greetd(), PACKAGE_DEFAULT);
  assert.deepEqual(pc.disabled(), ['greetd.service']);
  assert.equal(pc.backupLeft(), false);
  assert.equal(pc.autostartLeft(), false);
  assert.equal(fs.existsSync(pc.at('usr/local/bin/muthur')), false);
  assert.match(output, /no longer starts at boot/);
});

onMachine('installing twice does not leave a boot into removed commands', (pc) => {
  pc.install();
  pc.install();
  const output = pc.uninstall();
  assert.equal(pc.greetd(), null, 'greetd still has a config');
  assert.deepEqual(pc.disabled(), ['greetd.service']);
  assert.match(output, /no longer starts at boot/);
});

onMachine('a greeter the user had before comes back and keeps running', (pc) => {
  pc.write(pc.config, OWN_GREETER);
  pc.install();
  pc.uninstall();
  assert.equal(pc.greetd(), OWN_GREETER);
  assert.deepEqual(pc.disabled(), []);
});

onMachine('a greeter set up after the install is not touched', (pc) => {
  pc.write(pc.config, PACKAGE_DEFAULT);
  pc.install();
  pc.write(pc.config, OWN_GREETER);
  pc.uninstall();
  assert.equal(pc.greetd(), OWN_GREETER);
  assert.deepEqual(pc.disabled(), []);
});

for (const greetdScreen of [1, 7]) {
  test(`MUTHUR boots on the screen greetd is set up for (${greetdScreen})`, () => {
    const pc = machine({ greetdRunning: false, greetdScreen });
    try {
      pc.install();
      assert.match(pc.greetd(), new RegExp(`^vt = ${greetdScreen}$`, 'm'));
      assert.ok(pc.greetd().includes(`command = "${pc.at('tools/agreety')} --cmd `), 'the login after MUTHUR needs its full path');
    } finally {
      pc.remove();
    }
  });
}

onMachine('the installer starts greetd at boot and nothing else', (pc) => {
  pc.install();
  assert.deepEqual(pc.enabled(), ['enable greetd.service']);
});

onMachine('seatd that an older version switched on goes with MUTHUR', (pc) => {
  pc.write(pc.config, PACKAGE_DEFAULT);
  pc.install();
  pc.seatdFromOlderInstall();
  pc.uninstall();
  assert.deepEqual(pc.disabled(), ['greetd.service', 'seatd.service']);
});

onMachine('an update switches off seatd when it fails, and only then', (pc) => {
  pc.seatdFromOlderInstall();
  pc.install();
  assert.deepEqual(pc.disabled(), []);
  pc.seatdFromOlderInstall({ failed: true });
  pc.install();
  assert.deepEqual(pc.disabled(), ['seatd.service']);
});

onMachine('an update leaves a failed seatd alone when another session may use it', (pc) => {
  pc.write(pc.at('usr/share/wayland-sessions/muthur.desktop'), '');
  pc.write(pc.at('usr/share/wayland-sessions/sway.desktop'), '');
  pc.seatdFromOlderInstall({ failed: true });
  pc.install();
  assert.deepEqual(pc.disabled(), []);
});

onMachine('seatd stays on for another Wayland session', (pc) => {
  pc.seatdFromOlderInstall();
  pc.write(pc.config, PACKAGE_DEFAULT);
  pc.write(pc.at('usr/share/wayland-sessions/sway.desktop'), '');
  pc.install();
  pc.uninstall();
  assert.deepEqual(pc.disabled(), ['greetd.service']);
});

onMachine('removing a second install keeps the boot session of the first', (pc) => {
  pc.write(pc.config, PACKAGE_DEFAULT);
  pc.install();
  const before = pc.greetd();
  pc.uninstall('--prefix', pc.at('home/.local'));
  assert.equal(pc.greetd(), before);
  assert.deepEqual(pc.disabled(), []);
  assert.ok(fs.existsSync(pc.at('usr/bin/muthur-session')));
});

onMachine('a config MUTHUR did not write is left for the user to edit', (pc) => {
  const custom = `${OWN_GREETER}\n[initial_session]\ncommand = "/usr/bin/muthur-session"\nuser = "tester"\n`;
  pc.install();
  fs.rmSync(pc.config);
  pc.write(pc.config, custom);
  fs.chmodSync(pc.at('usr/local/bin/muthur-ui'), 0o644);
  const output = pc.uninstall();
  assert.equal(pc.greetd(), custom);
  assert.deepEqual(pc.disabled(), []);
  assert.match(output, /Edit it by hand/);
  assert.doesNotMatch(output, /no longer starts at boot/);
});
