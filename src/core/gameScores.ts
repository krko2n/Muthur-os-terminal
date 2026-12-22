// High-score bookkeeping for the built-in games.
// No React, no storage: covered by unit tests.

export type ScoreId = 'signal' | 'tactics' | 'cards';

export interface GameRecord {
  plays: number;
  highScore: number;
  bestMoves?: number;
  bestStreak?: number;
  lastPlayed: string;
}

export type GameRecords = Partial<Record<ScoreId, GameRecord>>;

export interface GameResult {
  score: number;
  /** Moves needed to win; fewer is better. Leave out for a lost game. */
  moves?: number;
  streak?: number;
  /** True once per game, false for a better score within the same game. */
  newGame: boolean;
}

export function applyResult(records: GameRecords, id: ScoreId, result: GameResult, now: Date): GameRecords {
  const previous = records[id];
  return {
    ...records,
    [id]: {
      plays: (previous?.plays ?? 0) + (result.newGame ? 1 : 0),
      highScore: Math.max(previous?.highScore ?? 0, result.score),
      bestMoves: result.moves == null ? previous?.bestMoves : Math.min(previous?.bestMoves ?? result.moves, result.moves),
      bestStreak: result.streak == null ? previous?.bestStreak : Math.max(previous?.bestStreak ?? 0, result.streak),
      lastPlayed: now.toISOString(),
    },
  };
}
