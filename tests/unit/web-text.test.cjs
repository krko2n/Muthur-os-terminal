const test = require('node:test');
const assert = require('node:assert/strict');
const { loadTs } = require('../helpers/load-ts.cjs');

const { resolveAddress, splitLinks } = loadTs('src/core/webText.ts');

test('the address bar opens sites and searches for everything else', () => {
  const home = 'muthur://manual';
  assert.equal(resolveAddress('  ', home), home);
  assert.equal(resolveAddress('muthur://manual', home), 'muthur://manual');
  assert.equal(resolveAddress('http://a.test/x', home), 'http://a.test/x');
  assert.equal(resolveAddress('archlinux.org/packages?q=vim', home), 'https://archlinux.org/packages?q=vim');
  for (const search of ['arch linux', 'node.js tutorial', '1.5+2', 'nostromo']) {
    assert.equal(
      resolveAddress(search, home),
      `https://lite.duckduckgo.com/lite/?q=${encodeURIComponent(search)}`,
    );
  }
});

const links = new Map([
  [1, { id: 1, url: 'https://a.test', text: 'Arch Linux' }],
  [2, { id: 2, url: 'https://b.test', text: 'Wiki' }],
]);

test('links inside text become their own segments', () => {
  assert.deepEqual(splitLinks('See [1] Arch Linux and [2] Wiki.', links), [
    { text: 'See ' },
    { text: 'Arch Linux', link: links.get(1) },
    { text: ' and ' },
    { text: 'Wiki', link: links.get(2) },
    { text: '.' },
  ]);
});

test('footnote numbers and unknown links stay plain text', () => {
  for (const text of ['Founded in 2002.[1] Later', 'items[1] = x', '[9] nowhere', '']) {
    assert.deepEqual(splitLinks(text, links), text ? [{ text }] : []);
  }
});
