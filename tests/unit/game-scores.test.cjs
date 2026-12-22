const test = require('node:test');
const assert = require('node:assert/strict');
const { loadTs } = require('../helpers/load-ts.cjs');

const { applyResult } = loadTs('src/core/gameScores.ts');
const now = new Date('2026-12-22T12:00:00Z');

test('the best result is kept, worse results only add a play', () => {
  let records = applyResult({}, 'tactics', { score: 500, moves: 9, newGame: true }, now);
  records = applyResult(records, 'tactics', { score: 300, moves: 14, newGame: true }, now);
  assert.deepEqual(records.tactics, {
    plays: 2, highScore: 500, bestMoves: 9, bestStreak: undefined, lastPlayed: now.toISOString(),
  });
});

test('a lost game does not count as the fastest win', () => {
  let records = applyResult({}, 'tactics', { score: 0, newGame: true }, now);
  assert.equal(records.tactics.bestMoves, undefined);
  records = applyResult(records, 'tactics', { score: 400, moves: 12, newGame: true }, now);
  assert.equal(records.tactics.bestMoves, 12);
});

test('a longer streak in the same game is not another play', () => {
  let records = applyResult({ signal: { plays: 3, highScore: 10, lastPlayed: '' } }, 'cards', { score: 15, streak: 1, newGame: true }, now);
  records = applyResult(records, 'cards', { score: 35, streak: 2, newGame: false }, now);
  assert.equal(records.cards.plays, 1);
  assert.equal(records.cards.bestStreak, 2);
  assert.equal(records.signal.plays, 3, 'other games are untouched');
});
