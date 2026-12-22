const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { loadTs } = require('../helpers/load-ts.cjs');

const { characterOf, isCharacterKey, keySequence } = loadTs('src/core/keyboard.ts');
const dir = path.join(__dirname, '../../public/keyboards');
const none = { shift: false, caps: false, ctrl: false, alt: false, altgr: false };

function layout(name) {
  // fatal: a byte that is not UTF-8 must fail here instead of showing as U+FFFD.
  const text = new TextDecoder('utf-8', { fatal: true }).decode(fs.readFileSync(path.join(dir, name)));
  return new Map(JSON.parse(text).rows.flat().map((key) => [key.code, key]));
}

const files = fs.readdirSync(dir).filter((file) => file.endsWith('.json'));

test('every layout is readable and maps each physical key once', () => {
  assert.ok(files.length >= 14, files.join());
  for (const file of files) {
    const text = fs.readFileSync(path.join(dir, file), 'utf8');
    const rows = JSON.parse(text).rows.flat();
    assert.equal(new Set(rows.map((key) => key.code)).size, rows.length, `${file} repeats a key code`);
    for (const key of rows) {
      assert.match(key.code, /^(Digit\d|Key[A-Z]|[A-Z][A-Za-z]+2?)$/, `${file}: ${key.code}`);
      if (!isCharacterKey(key)) continue;
      for (const value of [key.lower, key.shift, key.altgr ?? 'x']) {
        assert.equal([...value].length, 1, `${file}: ${key.code} types "${value}"`);
      }
    }
    // The letters a double-encoded file is full of.
    assert.doesNotMatch(text, /[ÃÂ\ufffd]/, `${file} has broken characters`);
  }
});

test('national layouts put letters where the real keyboards have them', () => {
  const expected = {
    'de-DE.json': { KeyY: 'z', KeyZ: 'y', Semicolon: 'ö', Minus: 'ß' },
    'fr-FR.json': { KeyQ: 'a', Digit2: 'é', Semicolon: 'm' },
    'sv-SE.json': { BracketLeft: 'å', Semicolon: 'ö', Quote: 'ä' },
    'tr-TR-Q.json': { KeyI: 'ı', Quote: 'i', BracketLeft: 'ğ' },
    'hu-HU.json': { BracketLeft: 'ő', Backslash: 'ű' },
    'pt-BR.json': { Semicolon: 'ç', Comma: ',', IntlRo: '/' },
  };
  for (const [file, keys] of Object.entries(expected)) {
    const map = layout(file);
    for (const [code, lower] of Object.entries(keys)) assert.equal(map.get(code).lower, lower, `${file} ${code}`);
  }
});

test('shift, caps lock and AltGr pick the right character', () => {
  const de = layout('de-DE.json');
  assert.equal(characterOf(de.get('Semicolon'), { ...none, caps: true }), 'Ö');
  assert.equal(characterOf(de.get('Semicolon'), { ...none, caps: true, shift: true }), 'ö');
  assert.equal(characterOf(de.get('Digit7'), { ...none, caps: true }), '7', 'caps lock leaves digits alone');
  assert.equal(characterOf(de.get('KeyQ'), { ...none, altgr: true }), '@');
});

test('modifier combinations reach the shell as control codes', () => {
  const us = layout('en-US.json');
  const send = (code, mods = {}, preset) => keySequence(us.get(code), { ...none, ...mods }, preset);
  assert.equal(send('KeyC', { ctrl: true }), '\x03');
  assert.equal(send('KeyC', { ctrl: true, caps: true }), '\x03');
  assert.equal(send('BracketLeft', { ctrl: true }), '\x1b');
  assert.equal(send('KeyB', { alt: true }), '\x1bb');
  assert.equal(send('Tab', { shift: true }), '\x1b[Z');
  assert.equal(send('ArrowRight'), '\x1b[C');
  assert.equal(send('ArrowRight', { ctrl: true }), '\x1b[1;5C');
  assert.equal(send('KeyW', {}, 'gaming'), '\x1b[A');
  assert.equal(send('Digit1', { shift: true }), '!');
  assert.equal(send('ShiftLeft'), '');
  assert.equal(send('MetaLeft'), '');
});
