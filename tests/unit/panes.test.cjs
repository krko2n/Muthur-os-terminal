const test = require('node:test');
const assert = require('node:assert/strict');
const { loadTs } = require('../helpers/load-ts.cjs');

const { arrange, leaves, mapLeaves, neighbour, removePane, resizeSplit, splitPane, takesOver } = loadTs('src/core/panes.ts');

// a | b
//   |---
//   | c | d
const grid = splitPane(splitPane(splitPane('a', 'a', 'b', 'row'), 'b', 'c', 'column'), 'c', 'd', 'row');

test('splitting halves only the pane it is used on', () => {
  const { rects } = arrange(grid);
  assert.deepEqual(leaves(grid), ['a', 'b', 'c', 'd']);
  assert.deepEqual(rects.get('a'), { left: 0, top: 0, width: 0.5, height: 1 });
  assert.deepEqual(rects.get('b'), { left: 0.5, top: 0, width: 0.5, height: 0.5 });
  assert.deepEqual(rects.get('c'), { left: 0.5, top: 0.5, width: 0.25, height: 0.5 });
  assert.deepEqual(rects.get('d'), { left: 0.75, top: 0.5, width: 0.25, height: 0.5 });
});

test('the panes always fill the tab', () => {
  const uneven = resizeSplit(resizeSplit(grid, [], 0.3), ['second', 'second'], 0.8);
  for (const root of [grid, uneven, removePane(uneven, 'b')]) {
    const space = [...arrange(root).rects.values()].reduce((sum, { width, height }) => sum + width * height, 0);
    assert.ok(Math.abs(space - 1) < 1e-9, `panes cover ${space} of the tab`);
  }
});

test('closing a pane gives its space to the neighbour, and the last one leaves nothing', () => {
  assert.deepEqual(removePane(grid, 'b'), { direction: 'row', ratio: 0.5, first: 'a', second: { direction: 'row', ratio: 0.5, first: 'c', second: 'd' } });
  assert.equal(takesOver(grid, 'b'), 'c');
  assert.equal(takesOver(grid, 'd'), 'c');
  assert.equal(takesOver(grid, 'a'), 'b');
  assert.equal(removePane('a', 'a'), null);
  assert.equal(takesOver('a', 'a'), null);
});

test('moving goes to the pane one can see on that side', () => {
  assert.equal(neighbour(grid, 'a', 'right'), 'b');
  assert.equal(neighbour(grid, 'b', 'left'), 'a');
  assert.equal(neighbour(grid, 'd', 'left'), 'c');
  assert.equal(neighbour(grid, 'c', 'left'), 'a');
  assert.equal(neighbour(grid, 'd', 'up'), 'b');
  assert.equal(neighbour(grid, 'b', 'down'), 'c');
  for (const [pane, side] of [['a', 'left'], ['a', 'up'], ['b', 'right'], ['d', 'down']]) assert.equal(neighbour(grid, pane, side), null, `${pane} ${side}`);
  const wideRight = resizeSplit(grid, ['second', 'second'], 0.2);
  assert.equal(neighbour(wideRight, 'b', 'down'), 'd', 'the longer shared edge wins');
});

test('a divider resizes its own split and never closes a pane', () => {
  const { dividers } = arrange(grid);
  assert.deepEqual(dividers.map(({ path }) => path.join('.')), ['', 'second', 'second.second']);
  const resized = resizeSplit(grid, dividers[1].path, 0.7);
  assert.equal(arrange(resized).rects.get('b').height, 0.7);
  assert.equal(arrange(resized).rects.get('a').width, 0.5);
  for (const ratio of [-1, 0, 1, 5, NaN]) {
    for (const { width, height } of arrange(resizeSplit(grid, [], ratio)).rects.values()) assert.ok(width > 0.02 && height > 0.02);
  }
});

test('names can be swapped without changing the layout', () => {
  const folders = mapLeaves(grid, (leaf, index) => `/${leaf}${index}`);
  assert.deepEqual(leaves(folders), ['/a0', '/b1', '/c2', '/d3']);
  assert.deepEqual(mapLeaves(folders, (leaf) => leaf[1]), grid);
});
