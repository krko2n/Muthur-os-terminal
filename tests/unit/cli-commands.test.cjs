// Phase 2 terminal commands: doctor, config validate, packages, permissions,
// wiki, and aliases. Core logic is tested directly; a fake probe stands in for
// the machine so failures can be simulated without breaking the host.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { loadTs, ROOT } = require('../helpers/load-ts.cjs');

const { runDoctorChecks, terminalOnlyReady, renderDoctor } = loadTs('src/core/doctor.ts');
const { validateMuthurConfig } = loadTs('src/core/config.ts');
const { loadPackageDir } = loadTs('src/packages/loader.ts');
const { packRoots, packDirs, findOnPath } = loadTs('src/core/paths.ts');
const { loadWikiEntries, searchWiki, findWikiEntry } = loadTs('src/core/wiki.ts');
const { resolveAlias } = loadTs('src/cli/aliases.ts');

function tmp() {
  return fs.mkdtempSync(path.join(os.tmpdir(), 'muthur-cli-test-'));
}

function probe(overrides = {}) {
  return {
    env: { SHELL: '/bin/bash', EDITOR: 'nano' },
    nodeVersion: 'v22.0.0',
    home: '/home/test',
    which: () => null,
    isExecutable: () => true,
    freeBytes: () => 50 * 1024 ** 3,
    configStatus: () => ({ ok: true, exists: false, path: '/home/test/.config/muthur/config.toml' }),
    packCount: () => 2,
    ...overrides,
  };
}

// ---- doctor ---------------------------------------------------------------

test('doctor: a healthy machine is ready even without the optional GUI and AI', () => {
  const checks = runDoctorChecks(probe());
  assert.equal(terminalOnlyReady(checks), true);
  assert.equal(checks.find((c) => c.name === 'gui').status, 'warn');
  assert.equal(checks.find((c) => c.name === 'ai').status, 'warn');
  assert.equal(checks.find((c) => c.name === 'gui').required, false);
});

test('doctor: an old Node, a broken shell or a malformed config make terminal mode not ready', () => {
  assert.equal(terminalOnlyReady(runDoctorChecks(probe({ nodeVersion: 'v16.20.0' }))), false);
  assert.equal(terminalOnlyReady(runDoctorChecks(probe({ isExecutable: () => false }))), false);
  const badConfig = probe({ configStatus: () => ({ ok: false, exists: true, path: 'x', error: 'Malformed config at x: line 2' }) });
  const checks = runDoctorChecks(badConfig);
  assert.equal(terminalOnlyReady(checks), false);
  assert.match(renderDoctor(checks), /\[FAIL\] config .*line 2/);
  assert.match(renderDoctor(checks), /Terminal-only ready: no/);
});

test('doctor: low disk and missing editor or packs are warnings, never failures', () => {
  const checks = runDoctorChecks(probe({ env: { SHELL: '/bin/bash' }, freeBytes: () => 100 * 1024 ** 2, packCount: () => 0 }));
  for (const name of ['editor', 'disk', 'packs']) {
    assert.equal(checks.find((c) => c.name === name).status, 'warn', name);
  }
  assert.equal(terminalOnlyReady(checks), true);
});

test('doctor: finds the GUI and an editor on PATH through the probe', () => {
  const found = { 'muthur-os-terminal': '/usr/bin/muthur-os-terminal', vim: '/usr/bin/vim' };
  const checks = runDoctorChecks(probe({ env: { SHELL: '/bin/zsh' }, which: (c) => found[c] ?? null }));
  assert.equal(checks.find((c) => c.name === 'gui').status, 'ok');
  assert.equal(checks.find((c) => c.name === 'editor').detail, 'vim');
});

// ---- config validate --------------------------------------------------------

test('config validate: missing file is valid; bad URL is an error; unknown keys are warnings', () => {
  const dir = tmp();
  assert.deepEqual(validateMuthurConfig(path.join(dir, 'none.toml')).errors, []);

  const file = path.join(dir, 'config.toml');
  fs.writeFileSync(file, '[ai]\nmodel = "llama3.2"\nbase_url = "localhost:11434"\nmodle = "typo"\n[gpu]\nmode = "fast"\n');
  const v = validateMuthurConfig(file);
  assert.equal(v.errors.length, 1);
  assert.match(v.errors[0], /base_url must be an http\(s\) URL/);
  assert.ok(v.warnings.some((w) => w.includes("'ai.modle'")), v.warnings.join('; '));
  assert.ok(v.warnings.some((w) => w.includes('[gpu]')));

  fs.writeFileSync(file, '[ai]\nmodel = "mistral"\nbase_url = "http://10.0.0.2:11434"\n');
  assert.deepEqual(validateMuthurConfig(file), { path: file, exists: true, errors: [], warnings: [] });
});

test('config validate: syntax errors carry the line number', () => {
  const file = path.join(tmp(), 'config.toml');
  fs.writeFileSync(file, '[ai]\nthis is wrong\n');
  assert.match(validateMuthurConfig(file).errors[0], /line 2/);
});

// ---- packages ---------------------------------------------------------------

test('package loader: the shipped packs load cleanly', () => {
  for (const dir of ['packs/survival-pack', 'games/example-terminal-game']) {
    const pkg = loadPackageDir(path.join(ROOT, dir));
    assert.equal(pkg.ok, true, pkg.errors.join('; '));
    assert.ok(pkg.fileCount > 0);
  }
});

test('package loader: reports bad JSON, missing entrypoints and unknown permissions', () => {
  const dir = path.join(tmp(), 'demo-pack');
  fs.mkdirSync(dir);
  fs.writeFileSync(path.join(dir, 'manifest.json'), '{ broken');
  assert.match(loadPackageDir(dir).errors[0], /not valid JSON/);

  fs.writeFileSync(path.join(dir, 'manifest.json'), JSON.stringify({
    id: 'demo-pack', name: 'Demo', version: '1.0.0', type: 'command',
    entrypoint: 'missing.js', permissions: ['fs.read', 'root.all'],
  }));
  const pkg = loadPackageDir(dir);
  assert.equal(pkg.ok, false);
  assert.ok(pkg.errors.some((e) => e.includes('Entrypoint not found: missing.js')));
  assert.ok(pkg.errors.some((e) => e.includes('Unknown permissions: root.all')));
  assert.deepEqual(pkg.permissions, ['fs.read']);

  assert.match(loadPackageDir(path.join(dir, 'nope')).errors[0], /Not a folder/);
});

test('pack roots honour MUTHUR_PACKS_DIR and XDG_DATA_HOME, skip missing folders, and dedupe', () => {
  const base = tmp();
  const xdgPacks = path.join(base, 'xdg', 'muthur', 'packs');
  fs.mkdirSync(xdgPacks, { recursive: true });
  const roots = packRoots({ MUTHUR_PACKS_DIR: path.join(ROOT, 'packs'), XDG_DATA_HOME: path.join(base, 'xdg') }, base);
  assert.equal(roots[0], path.join(ROOT, 'packs'));
  assert.ok(roots.includes(xdgPacks));
  assert.equal(packRoots({ MUTHUR_PACKS_DIR: path.join(base, 'missing'), XDG_DATA_HOME: path.join(base, 'x') }, base)
    .includes(path.join(base, 'missing')), false);
  assert.equal(new Set(packRoots({ MUTHUR_PACKS_DIR: xdgPacks, XDG_DATA_HOME: path.join(base, 'xdg') }, base)).size,
    packRoots({ MUTHUR_PACKS_DIR: xdgPacks, XDG_DATA_HOME: path.join(base, 'xdg') }, base).length);
  assert.deepEqual(packDirs([path.join(ROOT, 'packs')]).map((d) => path.basename(d)), ['muthur-manual', 'survival-pack']);
});

test('findOnPath only returns executable files', () => {
  const dir = tmp();
  fs.writeFileSync(path.join(dir, 'tool'), '#!/bin/sh\n', { mode: 0o755 });
  fs.writeFileSync(path.join(dir, 'plain'), 'x', { mode: 0o644 });
  assert.equal(findOnPath('tool', { PATH: dir }), path.join(dir, 'tool'));
  assert.equal(findOnPath('plain', { PATH: dir }), null);
  assert.equal(findOnPath('tool', { PATH: '' }), null);
});

// ---- wiki -------------------------------------------------------------------

function wikiFixture() {
  const pack = path.join(tmp(), 'field-pack');
  fs.mkdirSync(path.join(pack, 'wiki'), { recursive: true });
  const rows = [
    { title: 'Water purification', category: 'water', source: 'test', text: 'Boil water for one minute.' },
    { title: 'Radio basics', category: 'radio', source: 'test', text: 'Listen before transmitting. Water damages radios.' },
    { title: 'Shelter', category: 'shelter', source: 'test', text: 'Stay dry.' },
  ];
  fs.writeFileSync(path.join(pack, 'wiki', 'a.jsonl'), rows.map((r) => JSON.stringify(r)).join('\n') + '\nnot json\n');
  return loadWikiEntries([pack]);
}

test('wiki: loads entries, skipping broken lines', () => {
  const entries = wikiFixture();
  assert.equal(entries.length, 3);
  assert.equal(entries[0].pack, 'field-pack');
});

test('wiki: title matches rank above text matches and every word must match', () => {
  const entries = wikiFixture();
  assert.deepEqual(searchWiki(entries, 'water').map((h) => h.entry.title), ['Water purification', 'Radio basics']);
  assert.deepEqual(searchWiki(entries, 'water radio').map((h) => h.entry.title), ['Radio basics']);
  assert.deepEqual(searchWiki(entries, 'nothing-here'), []);
  assert.deepEqual(searchWiki(entries, '   '), []);
});

test('wiki: a title match outranks a category plus text match', () => {
  const entries = [
    { title: 'Purify', category: 'water', source: 't', text: 'Treat water before drinking.', pack: 'p' },
    { title: 'Water log', category: 'notes', source: 't', text: 'Daily notes.', pack: 'p' },
  ];
  assert.deepEqual(searchWiki(entries, 'water').map((h) => h.entry.title), ['Water log', 'Purify']);
});

test('wiki: open finds an exact title regardless of case, else the best match', () => {
  const entries = wikiFixture();
  assert.equal(findWikiEntry(entries, 'shelter').title, 'Shelter');
  assert.equal(findWikiEntry(entries, 'purif').title, 'Water purification');
  assert.equal(findWikiEntry(entries, 'xyz'), null);
});

test('wiki: the shipped packs are searchable', () => {
  const entries = loadWikiEntries(packDirs([path.join(ROOT, 'packs')]));
  assert.ok(entries.length > 0);
  assert.ok(searchWiki(entries, 'water').length > 0);
});

// ---- aliases ----------------------------------------------------------------

test('aliases map old names to canonical commands and keep extra arguments', () => {
  assert.deepEqual(resolveAlias(['info']), ['status']);
  assert.deepEqual(resolveAlias(['sysinfo']), ['status']);
  assert.deepEqual(resolveAlias(['conf']), ['config', 'show']);
  assert.deepEqual(resolveAlias(['perms']), ['permissions', 'list']);
  assert.deepEqual(resolveAlias(['pkg']), ['package', 'list']);
  assert.deepEqual(resolveAlias(['pkg', 'inspect', 'x']), ['package', 'inspect', 'x']);
  assert.deepEqual(resolveAlias(['status']), ['status']);
  assert.deepEqual(resolveAlias([]), []);
});
