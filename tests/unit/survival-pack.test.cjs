const test = require('node:test');
const assert = require('node:assert/strict');
const path = require('node:path');
const { loadTs } = require('../helpers/load-ts.cjs');

const { loadWikiEntries, searchWiki } = loadTs('src/core/wiki.ts');
const pack = path.join(__dirname, '../../packs/survival-pack');
const entries = loadWikiEntries([pack]);

test('every note is complete, sourced and written, not a placeholder', () => {
  assert.ok(entries.length >= 30, `only ${entries.length} entries`);
  assert.equal(new Set(entries.map((entry) => entry.title)).size, entries.length, 'titles repeat');
  for (const { title, source, category, text } of entries) {
    assert.ok(source && category, `${title} lacks a source or category`);
    assert.ok(text.length > 200 && text.length < 1100, `${title} is ${text.length} characters long`);
    assert.doesNotMatch(text, /placeholder|TODO|lorem/i, title);
  }
});

// What someone would type in a hurry must lead to the right note.
test('urgent searches find the right note first', () => {
  const expected = {
    bleeding: 'Severe bleeding',
    cpr: 'Someone is not breathing: CPR',
    boil: 'Water: make it safe by boiling',
    burns: 'Burns',
    'carbon monoxide': 'Carbon monoxide: the silent killer',
    earthquake: 'Earthquake',
    hypothermia: 'Too cold: hypothermia',
    flood: 'Flood',
  };
  for (const [query, title] of Object.entries(expected)) {
    assert.equal(searchWiki(entries, query, 3)[0]?.entry.title, title, `search for "${query}"`);
  }
});

// These numbers can hurt people when they are wrong. Changing one must be a
// decision, made together with its source.
test('safety-critical numbers match the published guidance', () => {
  const text = (title) => entries.find((entry) => entry.title === title).text;
  assert.match(text('Water: make it safe by boiling'), /rolling boil for 1 minute; above 2,000 metres \(6,500 feet\) boil for 3 minutes/);
  assert.match(text('Water: make it safe with bleach'), /5 to 9 percent.*2 drops per litre \(8 drops per US gallon\).*wait 30 minutes/s);
  assert.match(text('Diarrhoea and vomiting: replace fluids'), /1 litre of safe water, half a LEVEL teaspoon of salt and six LEVEL teaspoons of sugar/);
  assert.match(text('Someone is not breathing: CPR'), /5 to 6 cm, 100 to 120 times a minute/);
  assert.match(text('Severe bleeding'), /5 to 8 cm \(2 to 3 inches\) above the wound, never on a joint/);
  assert.match(text('Carbon monoxide: the silent killer'), /at least 6 metres \(20 feet\)/);
  assert.match(text('Food when the power is out'), /about 4 hours.*about 48 hours, a half-full one for 24.*above 4 C \(40 F\) for more than 2 hours/s);
});
