const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const { ROOT } = require('../helpers/load-ts.cjs');

const { releaseNotes } = require('../../scripts/release-notes.cjs');
const { PLACES, setVersion } = require('../../scripts/set-version.cjs');

const CHANGELOG = '# Changelog\n\n## [Unreleased]\n\nlater\n\n---\n\n## [1.2.0] - 2027-01-02\n\nIn short.\n\n### Added\n- new thing\n\n---\n\n## [1.1.0] - 2026-01-01\n\nold thing\n';

test('release notes hold the section of that version and nothing else', () => {
  const notes = releaseNotes(CHANGELOG, '1.2.0', { final: true });
  assert.match(notes, /new thing/);
  assert.doesNotMatch(notes, /later|old thing/);
  const order = ['In short.', '## Install', 'muthur-os-terminal_1.2.0_amd64.deb', '## All changes', 'new thing'].map((text) => notes.indexOf(text));
  assert.ok(order.every((place, index) => place >= 0 && place > (order[index - 1] ?? -1)), `summary, install, changes: ${order}`);
});

test('a release without notes or without a date is refused', () => {
  assert.throws(() => releaseNotes(CHANGELOG, '9.9.9'), /no section for 9\.9\.9/);
  const undated = CHANGELOG.replace('2027-01-02', 'not released yet');
  assert.match(releaseNotes(undated, '1.2.0'), /new thing/, 'a trial build may be undated');
  assert.throws(() => releaseNotes(undated, '1.2.0', { final: true }), /release date/);
});

test('setting the version changes every place and nothing else', () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'muthur-version-'));
  try {
    const files = [...new Set(PLACES.map(([file]) => file))];
    for (const file of files) {
      fs.mkdirSync(path.dirname(path.join(root, file)), { recursive: true });
      fs.copyFileSync(path.join(ROOT, file), path.join(root, file));
    }
    setVersion('7.8.9', root);
    for (const file of files) {
      const before = fs.readFileSync(path.join(ROOT, file), 'utf8').split('\n');
      const after = fs.readFileSync(path.join(root, file), 'utf8').split('\n');
      const changed = after.filter((line, index) => line !== before[index]);
      assert.equal(changed.length, PLACES.filter(([place]) => place === file).length, `${file}: ${changed}`);
      for (const line of changed) assert.match(line, /7\.8\.9/);
    }
    assert.throws(() => setVersion('latest', root), /Not a version number/);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test('every file of the packages exists, and commands can be run', () => {
  const { linux } = JSON.parse(fs.readFileSync(path.join(ROOT, 'src-tauri/tauri.conf.json'), 'utf8')).bundle;
  const files = { ...linux.appimage.files, ...linux.deb.files };
  assert.ok(Object.keys(files).includes('/usr/bin/muthur'));
  for (const [target, source] of Object.entries(files)) {
    if (source.startsWith('target/')) continue; // made by the build
    const file = path.join(ROOT, 'src-tauri', source);
    assert.ok(fs.existsSync(file), `${target}: ${source} is missing`);
    if (target.startsWith('/usr/bin/')) assert.ok(fs.statSync(file).mode & 0o111, `${target} is not executable`);
  }
});

test('the muthur launcher of the packages runs the native program and needs no Node.js', () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'muthur-launch-'));
  try {
    // The launcher as packaged, with the installed program replaced by a stand-in.
    const program = path.join(dir, 'muthur-native');
    fs.writeFileSync(program, '#!/bin/sh\necho "ran: $*"\n', { mode: 0o755 });
    const source = fs.readFileSync(path.join(ROOT, 'packaging/bin/muthur'), 'utf8');
    assert.ok(source.includes('exec /usr/lib/muthur/muthur "$@"'));
    const launcher = path.join(dir, 'muthur');
    fs.writeFileSync(launcher, source.replace('/usr/lib/muthur/muthur', program), { mode: 0o755 });
    for (const [args, env] of [[['wiki', 'search', 'water'], {}], [[], {}], [['status'], { DISPLAY: ':0' }]]) {
      const { status, stdout, stderr } = spawnSync(launcher, args, { encoding: 'utf8', env: { PATH: dir, ...env } });
      assert.equal(status, 0, stderr);
      assert.equal(stdout.trim(), `ran: ${args.join(' ')}`.trim());
    }
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
