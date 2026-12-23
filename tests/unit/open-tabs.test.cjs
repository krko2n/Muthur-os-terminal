const test = require('node:test');
const assert = require('node:assert/strict');
const { loadTs } = require('../helpers/load-ts.cjs');

const { MAX_SAVED_SHELLS, MAX_SAVED_TABS, foldersOf, parseSavedTabs, tabsToOpen } = loadTs('src/core/openTabs.ts');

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

const row = (first, second, ratio = 0.5) => ({ direction: 'row', ratio, first, second });

test('a split tab keeps its layout and the pane that had the keyboard', () => {
  const tab = { ...shell('/b'), panes: row('/a', { ...row('/b', '/c', 0.3), direction: 'column' }), activePane: 1 };
  assert.deepEqual(parseSavedTabs(JSON.stringify(saved([tab]))).tabs, [tab]);
});

test('a damaged layout falls back to one shell or a usable split', () => {
  const read = (tab) => parseSavedTabs(JSON.stringify(saved([{ ...shell('/a'), ...tab }]))).tabs[0];
  for (const panes of [5, null, {}, 'text', { direction: 'diagonal', first: '/a', second: '/b' }]) assert.deepEqual(read({ panes }), shell('/a'));
  assert.deepEqual(read({ panes: row('/a', 7, 'wide'), activePane: 9 }), { ...shell('/a'), panes: row('/a', ''), activePane: 1 });
  let deep = '/x';
  for (let i = 0; i < 300; i += 1) deep = row('/x', deep);
  assert.deepEqual(read({ panes: deep }), shell('/a'), 'hundreds of panes');
});

test('splits count towards the limit of shells', () => {
  const four = { ...shell('/'), panes: row(row('/', '/'), row('/', '/')), activePane: 0 };
  const { tabs } = parseSavedTabs(JSON.stringify(saved(Array(20).fill(four))));
  assert.equal(tabs.flatMap(foldersOf).length, MAX_SAVED_SHELLS);
});

test('starting from a folder that is open in a split goes to that pane', () => {
  const tab = { ...shell('/a'), panes: row('/a', '/work'), activePane: 0 };
  assert.deepEqual(tabsToOpen(saved([web('https://a.test'), tab]), '/work'), {
    tabs: [web('https://a.test'), { ...tab, folder: '/work', activePane: 1 }], active: 1,
  });
});
