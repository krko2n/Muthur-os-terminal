import type { ScoreId } from '../../core/gameScores';
import { GAME_REGISTRY } from '../games';
import { useScores } from '../games/scores';
import { GameIcon } from '../SystemIcons';
import { Choice, Fact, Note, Section } from './ui';

function bestOf(id: ScoreId, record: ReturnType<typeof useScores>[ScoreId]) {
  if (id === 'tactics') return { label: 'FASTEST WIN', value: record?.bestMoves ? `${record.bestMoves} moves` : 'None yet' };
  if (id === 'cards') return { label: 'LONGEST STREAK', value: record?.bestStreak ? String(record.bestStreak) : 'None yet' };
  return { label: 'LAST PLAYED', value: record?.lastPlayed ? new Date(record.lastPlayed).toLocaleDateString() : 'Never' };
}

export default function GamesTab() {
  const scores = useScores();
  return (
    <Section icon={<GameIcon size={14} />} title="GAMES">
      <Note>Games open in their own tab and keep running while you work in a shell. Scores stay on this machine.</Note>
      {GAME_REGISTRY.map((game) => {
        const record = scores[game.scoreId];
        const best = bestOf(game.scoreId, record);
        return (
          <div key={game.id} className="grid grid-cols-[1.4fr_1fr_1fr_1fr] gap-[0.5em]">
            <Choice title={game.name} body={game.description} onClick={() => window.dispatchEvent(new CustomEvent('open-game', { detail: game.id }))}>
              <span className="text-[0.85em] text-muthur-primary">PLAY</span>
            </Choice>
            <Fact label="HIGH SCORE" value={String(record?.highScore ?? 0)} />
            <Fact label="GAMES PLAYED" value={String(record?.plays ?? 0)} />
            <Fact label={best.label} value={best.value} />
          </div>
        );
      })}
    </Section>
  );
}
