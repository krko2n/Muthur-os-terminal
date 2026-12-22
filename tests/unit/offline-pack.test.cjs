const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { execFileSync } = require('node:child_process');
const { loadTs } = require('../helpers/load-ts.cjs');

const { offlinePackCommand } = loadTs('src/core/offlinePack.ts');
const script = path.join(__dirname, '../../scripts/muthur-offline-pack.sh');
const choice = { ai: false, wiki: true, maps: true, docs: true, aiModel: "it's", wikiUrl: '', mapUrl: '' };

test('addresses and names reach the installer quoted', () => {
  const command = offlinePackCommand({
    ...choice, ai: true,
    wikiUrl: ' https://kiwix.test/zim/wikipedia_en_mini.zim?mirror=1 ',
    mapUrl: 'https://maps.test/region.mbtiles',
  }, '--install');
  assert.match(command, /MUTHUR_AI_MODEL='it'\\''s' /);
  assert.match(command, /MUTHUR_WIKI_PACK='wikipedia_en_mini' MUTHUR_WIKI_ZIM_URL='https:\/\/kiwix\.test\/zim\/wikipedia_en_mini\.zim\?mirror=1' /);
  assert.match(command, /MUTHUR_MAP_REGION='region' MUTHUR_MAPS_URL='https:\/\/maps\.test\/region\.mbtiles' /);
  assert.match(command, / muthur-offline-pack --install$/);
});

test('the built command works with the real installer', () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'muthur-pack-'));
  try {
    const command = offlinePackCommand(choice, '--install').replace('muthur-offline-pack', `bash '${script}'`);
    execFileSync('bash', ['-c', command], { env: { ...process.env, MUTHUR_OFFLINE_DIR: dir }, stdio: 'pipe' });
    const manifest = JSON.parse(fs.readFileSync(path.join(dir, 'manifest.json'), 'utf8'));
    assert.equal(manifest.docs, true);
    assert.equal(manifest.ai, false);
    // Nothing could be downloaded without an address, so nothing may be claimed.
    assert.equal(manifest.maps, false);
    assert.equal(manifest.wiki, false);
    assert.ok(fs.existsSync(path.join(dir, 'docs/README.md')));
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
