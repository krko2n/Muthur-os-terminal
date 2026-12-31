// The Rust `muthur` program against the Node.js commands it replaces: both run
// the same command lines on the same files, and output and exit code have to
// match. The Rust one runs without Node.js on its PATH.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const { ROOT, buildNodeCli, buildRustCli } = require('../helpers/cli.cjs');

const work = fs.mkdtempSync(path.join(os.tmpdir(), 'muthur-parity-'));
test.after(() => fs.rmSync(work, { recursive: true, force: true }));

const nodeCli = buildNodeCli(path.join(work, 'node-cli'));
const rustCli = buildRustCli();

// ---- one set of files for both --------------------------------------------

const at = (...parts) => path.join(work, ...parts);
function write(file, content, mode = 0o644) {
  fs.mkdirSync(path.dirname(at(file)), { recursive: true });
  fs.writeFileSync(at(file), content, { mode });
  return at(file);
}

// A PATH that has a shell and an editor and no Node.js.
for (const tool of ['bash', 'vim']) write(`tools/${tool}`, '#!/bin/sh\n', 0o755);
write('tools/ollama', 'not executable');
fs.mkdirSync(at('home'));
fs.mkdirSync(at('empty'));

const manifest = (fields) => JSON.stringify({ id: 'demo', name: 'Demo', version: '1.0.0', type: 'data', ...fields });
const packages = {
  complete: manifest({
    id: 'complete', description: 'About it', author: 'Me', license: 'MIT', entrypoint: 'manifest.json',
    dependencies: ['a', 'b'], permissions: ['fs.read', 'net.local'],
  }),
  'other-folder': manifest(),
  'wrong-fields': manifest({ id: '-Bad', type: 'virus', name: '', version: 3, author: 5, dependencies: 'x' }),
  'wrong-lists': manifest({ id: 'wrong-lists', dependencies: ['a', 1], entrypoint: 'missing.js', permissions: ['fs.read', 'root.all', 7, null] }),
  'no-entry': manifest({ id: 'no-entry', entrypoint: '/missing.js' }),
  'permissions-text': manifest({ id: 'permissions-text', permissions: 'fs.read' }),
  'empty-texts': manifest({ id: 'empty-texts', description: '', entrypoint: '', dependencies: [], permissions: [] }),
  'not-an-object': '[1, 2]',
  nothing: 'null',
};
for (const [name, text] of Object.entries(packages)) write(`packs/${name}/manifest.json`, text);
write('packs/complete/deep/er/file.txt', 'x');
write('packs/no-manifest/readme.txt', 'x');
const rows = [
  { title: 'Water purification', category: 'water', source: 'test', text: `${'Before. '.repeat(20)}Boil WATER for one minute.${' After.'.repeat(20)}` },
  { title: 'Radio', text: 'Listen before transmitting. Water damages radios.' },
  { title: 'Short', category: 'x', text: 'needle' },
  { title: 'Žltá voda 🚀', category: 'İstanbul', text: `${'🚀'.repeat(45)} pitná voda ${'🚀'.repeat(45)}` },
  { title: 'beta', category: 'same', text: 'tie' },
  { title: 'Alpha', category: 'same', text: 'tie' },
  { title: 'alpha', category: 'same', text: 'tie' },
  { title: '10 things', category: 'same', text: 'tie' },
  { title: '(note)', category: 'same', text: 'tie' },
  { title: 'al pha', category: 'same', text: 'tie' },
];
write('packs/complete/wiki/b.jsonl', `${rows.map((row) => JSON.stringify(row)).join('\r\n')}\nnot json\nnull\n{"title":1,"text":"x"}\n`);
write('packs/complete/wiki/a/first.jsonl', '{"title":"short","text":"found first"}\n');
fs.symlinkSync(at('packs/complete'), at('packs/a-link'));

const BASE = {
  PATH: at('tools'), HOME: at('home'), SHELL: '/bin/sh', LANG: 'C.UTF-8',
  XDG_CONFIG_HOME: at('home/config'), MUTHUR_PACKS_DIR: path.join(ROOT, 'packs'),
};

/** What differs from run to run or by design; everything else must be equal. */
function comparable(text) {
  return text
    // There is no Node.js to report on any more.
    .replace(/^Node: .*\n/m, '')
    .replace(/^\[ OK \] node .*\n/m, '')
    // The full-screen interface exists only in the Rust program.
    .replace(/^  shell  .*\n/m, '')
    .replace(/^Planned: shell, exec$/m, 'Planned: exec')
    // Read twice, a moment apart.
    .replace(/^Uptime: (\d+d )?(\d+h )?\d+m$/m, 'Uptime: read')
    .replace(/^(Memory|Load average): .*$/gm, (line) => line.replace(/\d+(\.\d+)?/g, '0').replace(/MiB/g, 'GiB'))
    .replace(/\d+(\.\d+)? (GiB|MiB) free in/, '0 free in')
    // The two JSON readers word their complaints differently.
    .replace(/(not valid JSON: ).*/g, '$1...');
}

function run(program, args, env) {
  const { status, stdout, stderr } = spawnSync(program[0], [...program.slice(1), ...args], { cwd: ROOT, env: { ...BASE, ...env }, encoding: 'utf8' });
  return { status, stdout: comparable(stdout), stderr: comparable(stderr) };
}

function same(args, env = {}, expectedStatus) {
  const expected = run([process.execPath, nodeCli], args, env);
  assert.doesNotMatch(expected.stderr, /^\s+at /m, 'the Node.js command crashed, so there is nothing to compare');
  assert.deepEqual(run([rustCli], args, env), expected);
  if (expectedStatus !== undefined) assert.equal(expected.status, expectedStatus);
}

// ---- the comparison --------------------------------------------------------

const ownPacks = { MUTHUR_PACKS_DIR: at('packs') };
const noPacks = { MUTHUR_PACKS_DIR: at('empty') };
const commandLines = [
  [0, ''], [0, 'help'], [0, '--help'], [0, '-h'], [0, '--version'], [0, '-v'], [0, 'version'],
  [1, 'bogus'], [1, 'Status'],
  [0, 'status'], [0, 'status ignored'], [0, 'info'], [0, 'sysinfo'],
  [0, 'doctor'], [0, 'check'],
  [0, 'config'], [0, 'config -h'], [0, 'config show'], [0, 'config validate'], [1, 'config bogus'], [0, 'conf'], [0, 'settings x'],
  [0, 'package'], [0, 'package --help'], [0, 'package list'], [1, 'package bogus'], [1, 'package inspect'], [1, 'package validate'],
  [0, 'package inspect packs/survival-pack'], [0, 'package inspect ./packs//muthur-manual/'], [0, 'package validate packs/survival-pack/../muthur-manual'],
  [1, 'package validate src'], [1, 'package inspect nowhere'], [1, 'package validate package.json'], [0, 'pkg'], [0, 'pkg inspect packs/survival-pack'],
  [0, 'permissions'], [0, 'permissions list'], [0, 'perms'], [1, 'permissions check'], [1, 'permissions bogus'],
  [0, 'wiki'], [0, 'wiki --help'], [0, 'wiki water'], [0, 'wiki search water boil'], [0, 'wiki search WATER'], [1, 'wiki search'], [1, 'wiki search zzzz'],
  [0, 'wiki open Keyboard shortcuts'], [0, 'wiki open radio'], [1, 'wiki open'], [1, 'wiki open zzzz'],
];
for (const [status, line] of commandLines) {
  test(`same answer: muthur ${line}`, () => same(line.split(' ').filter(Boolean), {}, status));
}

test('same answer for good and broken packages', () => {
  same(['package', 'list'], ownPacks, 0);
  for (const name of [...Object.keys(packages), 'no-manifest', 'a-link']) {
    same(['package', 'inspect', at('packs', name)]);
    same(['package', 'validate', at('packs', name)]);
  }
  write('packs/broken/manifest.json', '{ broken');
  same(['package', 'validate', at('packs/broken')], {}, 1);
});

test('same search results, order and excerpts', () => {
  for (const words of ['water', 'boil minute', 'same', 'TIE', 'voda', 'istanbul', '🚀', 'needle', 'short', 'alpha', 'before water', 'test', 'zzzz', '  ']) {
    same(['wiki', 'search', words], ownPacks);
    same(['wiki', 'open', words], ownPacks);
  }
  // Every word of the shipped notes that stands in a title.
  const words = new Set();
  for (const file of ['survival-pack/wiki/survival-field-manual.jsonl', 'muthur-manual/wiki/muthur-manual.jsonl']) {
    for (const line of fs.readFileSync(path.join(ROOT, 'packs', file), 'utf8').split('\n').filter(Boolean)) {
      words.add(JSON.parse(line).title.split(/\W+/).find((word) => word.length > 3) ?? 'water');
    }
  }
  assert.ok(words.size > 20);
  for (const word of words) same(['wiki', word], {}, 0);
});

test('same answer without packs', () => {
  for (const line of [['package', 'list'], ['wiki', 'water'], ['doctor']]) {
    same(line, noPacks);
    same(line, { MUTHUR_PACKS_DIR: at('missing') });
  }
});

test('same reading of config.toml', () => {
  const files = [
    '', '# only a note\n', '[ai]\nmodel = "llama3.2"\nbase_url = "http://localhost:11434"\n',
    '[ai]\r\nmodel = \'single\' # note\r\n', '[ai] # note\nmodel="no spaces"', '[ai]\nmodel = "a \\"b\\" \\\\c"\n', '[ai]\nmodel = "a # b"\n',
    'top = 1\n[ai]\nmodle = "typo"\n[gpu]\nmode = "fast"\n[ai]\nmodel = "again"\nmodel = "last"\n',
    '[ai]\nmodel = ""\nbase_url = "localhost:11434"\n', '[ai]\nmodel = 5\nbase_url = -1.50\n', '[ai]\nmodel = true\nbase_url = false\n',
    '[ai]\nbase_url = "http://"\n', '[ai]\nbase_url = "ftp://x"\n', '[ai]\nmodel = "  "\n',
    '[ai]\nthis is wrong\n', '[ai\n', '[]\n', '[ai]\nlist = [1, 2]\n', '[ai]\nmodel = "open\n', '[ai]\nmodel = 1e5\n', 'a.b = 1\n', '\ufeff[ai]\nmodel = "bom"\n',
  ];
  files.forEach((text, index) => {
    const env = { MUTHUR_CONFIG: write(`config-${index}.toml`, text) };
    for (const line of [['config', 'show'], ['config', 'validate'], ['doctor'], ['status']]) same(line, env);
  });
  same(['config', 'show'], { MUTHUR_AI_MODEL: 'mine', MUTHUR_AI_BASE_URL: 'http://mine', MUTHUR_CONFIG: at('config-2.toml') }, 0);
  same(['config', 'show'], { XDG_CONFIG_HOME: '' }, 0);
});

test('same verdict of the doctor on a machine that is not ready', () => {
  same(['doctor'], { SHELL: '/etc/passwd' }, 1);
  same(['status'], { SHELL: '/etc/passwd' }, 0);
  same(['doctor'], { SHELL: '', PATH: at('empty') }, 1);
  same(['doctor'], { SHELL: '' }, 0);
  same(['doctor'], { EDITOR: 'emacs' }, 0);
});

test('same warnings about shell commands', () => {
  const commands = [
    'rm -rf /', 'rm -fr x', 'rm -r x', 'rm -r --force x', 'rm -r a; ls -f', 'RM -RF /', 'xrm -rf /', 'érm -rf /', 'rm\u00a0-rf /', 'rm\t-rf /',
    'mkfs.ext4 /dev/sda', 'mkfs', 'cryptsetup luksFormat x', 'dd if=/dev/zero of=x', 'add if=/dev/zero', 'dd bs=1 if=x of=y',
    'curl x | sh', 'curl x > y', 'wget -qO - x | bash', 'wget -q -O - x fish', 'chmod -R 777 /', 'chmod -R 755 /', 'chown -R a b',
    ':(){ :|:& };:', ':( ) { : | : & } ;', 'sudo ls', 'xsudo ls', 'x;sudo ls', 'apt install x', 'apt-get dist-upgrade', 'apt list',
    'pacman -Syu', 'pacman -Ss x', 'npm install', 'npm run install', 'cargo install x', 'systemctl restart x', 'systemctl status x',
    'sudo rm -rf / && apt remove x; systemctl stop y', 'ls\nrm -rf /', '  ls  ', '\ufeff ls \u00a0', 'ls 100%s %d',
  ];
  for (const command of commands) same(['permissions', 'check', command]);
  same(['permissions', 'check', 'rm', '-rf', '/'], {}, 2);
  same(['permissions', 'check', '   '], {}, 1);
});

// ---- what only the Rust program has to do -----------------------------------

test('the full-screen interface is listed, and refuses to start without a terminal', () => {
  const help = spawnSync(rustCli, ['help'], { env: BASE, encoding: 'utf8' });
  assert.match(help.stdout, /^  shell  +the full-screen interface/m);
  assert.doesNotMatch(help.stdout, /^Planned: .*shell/m);
  const { status, stdout, stderr } = spawnSync(rustCli, ['shell'], { env: BASE, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] });
  assert.equal(status, 1);
  assert.equal(stdout, '');
  assert.match(stderr, /^muthur shell: the interface needs a terminal/);
});

test('output into a closed pipe is not an error', () => {
  const script = '"$0" "$@" | true; echo "${PIPESTATUS[0]}"';
  const { stdout, stderr } = spawnSync('/bin/bash', ['-c', script, rustCli, 'wiki', 'water'], { env: BASE, encoding: 'utf8' });
  assert.equal(stderr, '');
  assert.equal(stdout, '0\n');
});

test('output that cannot be written is an error', { skip: !fs.existsSync('/dev/full') }, () => {
  const { status, stderr } = spawnSync(rustCli, ['status'], { env: BASE, encoding: 'utf8', stdio: ['ignore', fs.openSync('/dev/full', 'w'), 'pipe'] });
  assert.equal(status, 1);
  assert.match(stderr, /cannot write the output/);
});
