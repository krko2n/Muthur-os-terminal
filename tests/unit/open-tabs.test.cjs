const test = require('node:test');
const assert = require('node:assert/strict');
const { loadTs } = require('../helpers/load-ts.cjs');

const { MAX_SAVED_TABS, parseSavedTabs, tabsToOpen } = loadTs('src/core/openTabs.ts');

const shell = (folder) => ({ type: 'shell', folder });
const web = (address) => ({ type: 'web', address });
const saved = (tabs, active = 0, starts = 0) => ({ tabs, active, starts });

test('saved tabs come back in order with the same one on screen', () => {
  const tabs = [shell('/home/a'), web('https://one.test/'), shell('/srv')];
  const read = parseSavedTabs(JSON.stringify(saved(tabs, 2)));
  assert.deepEqual(tabsToOpen(read), { tabs, active: 2 });
});

test('damaged data is ignored instead of breaking the start', () => {
  for (const raw of [null, '', '{', '[]', '{"tabs":5}', '"text"']) assert.equal(parseSavedTabs(raw), null, String(raw));
  assert.deepEqual(tabsToOpen(null), { tabs: [shell('')], active: 0 });
});

test('entries that cannot be opened are dropped and the active tab stays the same one', () => {
  const read = parseSavedTabs(JSON.stringify(saved([
    web('javascript:alert(1)'), web('file:///etc/passwd'), null, { type: 'command', run: 'reboot' }, shell('/a'), web('https://b.test'),
  ], 5)));
  assert.deepEqual(read, saved([shell('/a'), web('https://b.test')], 1));
});

test('a shell with an unusable folder still opens, in the default folder', () => {
  assert.deepEqual(parseSavedTabs(JSON.stringify(saved([shell('relative'), { type: 'shell' }]))).tabs, [shell(''), shell('')]);
});

test('a huge list does not start hundreds of shells', () => {
  const read = parseSavedTabs(JSON.stringify(saved(Array(500).fill(shell('/')), 400)));
  assert.equal(read.tabs.length, MAX_SAVED_TABS);
  assert.ok(read.active < MAX_SAVED_TABS);
});

test('there is always a shell, without taking over the screen', () => {
  assert.deepEqual(tabsToOpen(saved([web('https://a.test'), web('https://b.test')], 1)), {
    tabs: [shell(''), web('https://a.test'), web('https://b.test')], active: 2,
  });
  assert.deepEqual(tabsToOpen(saved([])), { tabs: [shell('')], active: 0 });
});

test('two failed starts in a row lead to one plain shell', () => {
  const tabs = [shell('/broken/mount'), web('https://a.test')];
  assert.equal(tabsToOpen(saved(tabs, 0, 1)).tabs.length, 2, 'one failure can be bad luck');
  assert.deepEqual(tabsToOpen(saved(tabs, 0, 2)), { tabs: [shell('')], active: 0 });
});

test('starting from a folder opens a shell there, once', () => {
  const tabs = [shell('/home/a'), web('https://a.test')];
  assert.deepEqual(tabsToOpen(saved(tabs, 1), '/work'), { tabs: [...tabs, shell('/work')], active: 2 });
  assert.deepEqual(tabsToOpen(saved(tabs, 1), '/home/a'), { tabs, active: 0 });
  assert.deepEqual(tabsToOpen(null, '/work'), { tabs: [shell('/work')], active: 0 });
});
