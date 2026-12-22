import { useEffect, useState } from 'react';
import { applyResult, type GameRecords, type GameResult, type ScoreId } from '../../core/gameScores';

// Same key and layout as before, so existing high scores carry over.
const STORAGE_KEY = 'muthur-game-memory';
const CHANGED = 'muthur-scores-changed';

function readStore(): { records?: GameRecords } {
  try {
    return JSON.parse(window.localStorage.getItem(STORAGE_KEY) || '{}') ?? {};
  } catch {
    return {};
  }
}

export function recordScore(id: ScoreId, result: GameResult) {
  const store = readStore();
  const records = applyResult(store.records ?? {}, id, result, new Date());
  window.localStorage.setItem(STORAGE_KEY, JSON.stringify({ ...store, records }));
  window.dispatchEvent(new Event(CHANGED));
}

export function useScores(): GameRecords {
  const [records, setRecords] = useState<GameRecords>(() => readStore().records ?? {});
  useEffect(() => {
    const refresh = () => setRecords(readStore().records ?? {});
    window.addEventListener(CHANGED, refresh);
    return () => window.removeEventListener(CHANGED, refresh);
  }, []);
  return records;
}
