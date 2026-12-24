// 'make update' with real git repositories: an official one and a user's
// clone in a temporary folder. install.sh is a stand-in that records how it was
// called; the installer itself is tested elsewhere.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const { ROOT } = require('../helpers/load-ts.cjs');

const INSTALLER = `#!/bin/bash
echo "$MUTHUR_ALLOW_PRIVILEGED_INSTALL $(cat version.txt) $*" >> "$HOME/installs.log"
[ -e broken ] && { echo "error: this version does not build"; exit 1; }
while [ "$1" != --prefix ]; do shift; done
mkdir -p "$2/bin" && echo app > "$2/bin/muthur-bin"
`;

function withClone(check) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'muthur-update-'));
  const at = (...parts) => path.join(root, ...parts);
  const write = (file, text, mode = 0o644) => {
    fs.mkdirSync(path.dirname(at(file)), { recursive: true });
    fs.writeFileSync(at(file), text, { mode });
  };
  // No name or e-mail set up, as on a new system; commits below bring their own.
  const env = { PATH: `${at('tools')}:/usr/bin:/bin`, HOME: at('home'), TMPDIR: root, GIT_CONFIG_NOSYSTEM: '1' };
  const git = (repo, ...args) => {
    const { status, stdout, stderr } = spawnSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@example.invalid', ...args], { cwd: at(repo), encoding: 'utf8', env });
    assert.equal(status, 0, `git ${args.join(' ')}: ${stderr}`);
    return stdout.trim();
  };
  const commit = (repo, files) => {
    for (const [file, text] of Object.entries(files)) write(`${repo}/${file}`, text);
    git(repo, 'add', '-A');
    git(repo, 'commit', '-q', '-m', Object.keys(files).join(' '));
  };

  fs.mkdirSync(at('home'), { recursive: true });
  for (const tool of ['npm', 'cargo']) write(`tools/${tool}`, '#!/bin/sh\n', 0o755);
  write('tools/sudo', '#!/bin/sh\necho "$*" >> "$HOME/sudo.log"\n', 0o755);
  fs.mkdirSync(at('official'));
  git('official', 'init', '-q', '-b', 'main');
  commit('official', {
    'scripts/muthur-update.sh': fs.readFileSync(path.join(ROOT, 'scripts/muthur-update.sh'), 'utf8'),
    'scripts/install.sh': INSTALLER,
    'src-tauri/Cargo.toml': 'version = "0.2.0"\n',
    'version.txt': 'one',
    'notes.txt': 'official\n',
  });
  git('.', 'clone', '-q', at('official'), at('clone'));
  write('home/.config/muthur/install-prefix', `${at('home/.local')}\n`);

  try {
    check({
      write,
      commit,
      git,
      read: (file) => fs.readFileSync(at(file), 'utf8'),
      exists: (file) => fs.existsSync(at(file)),
      prefix: at('home/.local'),
      installs: () => (fs.existsSync(at('home/installs.log')) ? fs.readFileSync(at('home/installs.log'), 'utf8').trim().split('\n') : []),
      forgetPrefix: () => fs.rmSync(at('home/.config'), { recursive: true }),
      update() {
        const { status, stdout, stderr } = spawnSync('bash', ['scripts/muthur-update.sh'], {
          cwd: at('clone'), encoding: 'utf8', input: '', env: { ...env, MUTHUR_PREFIX: at('elsewhere') },
        });
        return { status, output: stdout + stderr };
      },
    });
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
}

test('an update runs the installer of the new version for the recorded prefix', () => {
  withClone((pc) => {
    pc.commit('official', { 'version.txt': 'two' });
    const { status, output } = pc.update();
    assert.equal(status, 0, output);
    assert.deepEqual(pc.installs(), [`1 two --quiet --no-deps --no-ollama --no-boot --prefix ${pc.prefix}`]);
    assert.match(output, /UPDATE COMPLETE/);
    assert.equal(pc.exists('home/sudo.log'), false, 'an install in the home folder needs no sudo');
  });
});

test('without a record the update asks for sudo and uses the default prefix', () => {
  withClone((pc) => {
    pc.forgetPrefix();
    const { status, output } = pc.update();
    assert.equal(status, 0, output);
    assert.match(pc.installs()[0], /--prefix \S+\/elsewhere$/);
    if (process.getuid() !== 0) assert.match(pc.read('home/sudo.log'), /^-v$/m);
  });
});

test('local changes are not part of the update and come back', () => {
  withClone((pc) => {
    pc.commit('official', { 'version.txt': 'two' });
    pc.write('clone/notes.txt', 'mine\n');
    pc.write('clone/new.txt', 'mine too\n');
    const { status, output } = pc.update();
    assert.equal(status, 0, output);
    assert.equal(pc.read('clone/notes.txt'), 'mine\n');
    assert.equal(pc.read('clone/new.txt'), 'mine too\n');
    assert.equal(pc.git('clone', 'stash', 'list'), '');
  });
});

test('a failed update says why and brings local changes back', () => {
  withClone((pc) => {
    pc.commit('official', { broken: '' });
    pc.write('clone/notes.txt', 'mine\n');
    const { status, output } = pc.update();
    assert.equal(status, 1);
    assert.match(output, /UPDATE FAILED[\s\S]*this version does not build/);
    assert.equal(pc.read('clone/notes.txt'), 'mine\n');
  });
});

test('local changes that clash with the new version stay in the stash', () => {
  withClone((pc) => {
    pc.commit('official', { 'notes.txt': 'rewritten\n' });
    pc.write('clone/notes.txt', 'mine\n');
    const { status, output } = pc.update();
    assert.equal(status, 0, output);
    assert.match(output, /They are safe in: git stash list/);
    assert.equal(pc.read('clone/notes.txt'), 'rewritten\n');
    assert.match(pc.git('clone', 'stash', 'show', '-p'), /\+mine/);
  });
});

test('an older stash of the user is left alone', () => {
  withClone((pc) => {
    pc.write('clone/notes.txt', 'put away on purpose\n');
    pc.git('clone', 'stash', 'push', '-q');
    assert.equal(pc.update().status, 0);
    assert.equal(pc.read('clone/notes.txt'), 'official\n');
    assert.notEqual(pc.git('clone', 'stash', 'list'), '');
  });
});

test('commits of your own are kept on a branch when the histories differ', () => {
  withClone((pc) => {
    pc.commit('clone', { 'own.txt': 'my work\n' });
    const own = pc.git('clone', 'rev-parse', 'HEAD');
    pc.commit('official', { 'version.txt': 'two' });
    const { status, output } = pc.update();
    assert.equal(status, 0, output);
    assert.equal(pc.read('clone/version.txt'), 'two');
    const branch = output.match(/branch (before-update-\S+?)(?:\u001b|\s)/)?.[1];
    assert.ok(branch, output);
    assert.equal(pc.git('clone', 'rev-parse', branch), own);
  });
});

test('without a network nothing is installed', () => {
  withClone((pc) => {
    pc.git('clone', 'remote', 'set-url', 'origin', '/nowhere');
    const { status, output } = pc.update();
    assert.equal(status, 1);
    assert.match(output, /could not be fetched/);
    assert.deepEqual(pc.installs(), []);
  });
});
