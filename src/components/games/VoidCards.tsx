import { useMemo, useState } from 'react';
import { playSound } from '../../audio';
import { isTutorialSeen, Metric, TutorialOverlay, type GameTutorial } from './GameTutorial';
import { recordScore } from './scores';
import { useGameKeys } from './useGameKeys';

interface VoidCardsProps {
  /** The game's tab is on screen, so it gets the keyboard. */
  active: boolean;
}

const TUTORIAL: GameTutorial = {
  name: 'VOID CARDS',
  objective: 'Predict whether the next card rank will be HIGHER, LOWER, or EQUAL to build streaks and score.',
  controls: [
    { key: 'HIGHER', action: 'Predict next card has a higher rank' },
    { key: 'EQUAL', action: 'Predict next card has the same rank' },
    { key: 'LOWER', action: 'Predict next card has a lower rank' },
    { key: 'SHUFFLE', action: 'Reset the deck and start over' },
  ],
};

const CARD_SUITS = ['SYS', 'ORB', 'BIO', 'SEC'] as const;

interface ArcadeCard {
  suit: string;
  rank: number;
}

function createArcadeDeck() {
  const cards: ArcadeCard[] = [];
  CARD_SUITS.forEach((suit) => {
    for (let rank = 1; rank <= 12; rank += 1) {
      cards.push({ suit, rank });
    }
  });
  return shuffleArcadeDeck(cards);
}

function shuffleArcadeDeck(cards: ArcadeCard[]) {
  const next = [...cards];
  for (let index = next.length - 1; index > 0; index -= 1) {
    const swap = Math.floor(Math.random() * (index + 1));
    [next[index], next[swap]] = [next[swap], next[index]];
  }
  return next;
}

function cardLabel(card: ArcadeCard) {
  const rank = card.rank === 1 ? 'A' : card.rank === 11 ? 'J' : card.rank === 12 ? 'Q' : String(card.rank);
  return `${card.suit}-${rank}`;
}

export default function VoidCards({ active }: VoidCardsProps) {
  const [showTutorial, setShowTutorial] = useState(() => !isTutorialSeen(TUTORIAL));
  const initialDeck = useMemo(() => createArcadeDeck(), []);
  const [deck, setDeck] = useState<ArcadeCard[]>(initialDeck.slice(1));
  const [current, setCurrent] = useState<ArcadeCard>(initialDeck[0]);
  const [score, setScore] = useState(0);
  const [streak, setStreak] = useState(0);
  const [round, setRound] = useState(1);
  const [status, setStatus] = useState('PREDICT NEXT');
  const [lastCard, setLastCard] = useState<ArcadeCard | null>(null);

  const reset = () => {
    const nextDeck = createArcadeDeck();
    setCurrent(nextDeck[0]);
    setDeck(nextDeck.slice(1));
    setScore(0);
    setStreak(0);
    setRound(1);
    setStatus('PREDICT NEXT');
    setLastCard(null);
    playSound('granted', 0.1);
  };

  const predict = (choice: 'hi' | 'lo' | 'eq') => {
    const source = deck.length ? deck : createArcadeDeck();
    const nextCard = source[0];
    const remaining = source.slice(1);
    const diff = nextCard.rank - current.rank;
    const correct = (choice === 'hi' && diff > 0) || (choice === 'lo' && diff < 0) || (choice === 'eq' && diff === 0);

    setLastCard(current);
    setCurrent(nextCard);
    setDeck(remaining.length ? remaining : createArcadeDeck());
    setRound((prev) => prev + 1);
    const newGame = round === 1;

    if (correct) {
      const nextStreak = streak + 1;
      const nextScore = score + 10 + nextStreak * 5;
      setStreak(nextStreak);
      setScore(nextScore);
      setStatus(`GOOD ${nextStreak}`);
      recordScore('cards', { score: nextScore, streak: nextStreak, newGame });
      playSound('game', 0.1);
    } else {
      setStreak(0);
      const nextScore = Math.max(0, score - 8);
      setScore(nextScore);
      setStatus('BAD READ');
      if (newGame) recordScore('cards', { score: nextScore, newGame });
      playSound('error', 0.07);
    }
  };

  useGameKeys(active && !showTutorial, {
    h: () => predict('hi'),
    e: () => predict('eq'),
    l: () => predict('lo'),
    s: reset,
  });

  return (
    <div className={`relative flex flex-col items-center justify-center w-full h-full p-[3vh]`}>
      {showTutorial && <TutorialOverlay tutorial={TUTORIAL} onDismiss={() => setShowTutorial(false)} />}

      <div className="text-[1.6vh] tracking-[0.3em] font-display mb-[2vh] text-muthur-primary opacity-80">
        VOID CARDS
      </div>

      <div className={`grid grid-cols-[1fr_0.5fr] gap-[3vh] max-w-[80vh] w-full flex-1 min-h-0`}>
        <div className="grid grid-rows-[1fr_auto] gap-[0.7vh] min-h-0">
          <div className="grid grid-cols-2 gap-[1vh] min-h-0">
            <div className={`border border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.18)] bg-[rgba(var(--color-r),var(--color-g),var(--color-b),0.05)] flex flex-col items-center justify-center min-h-0`}>
              <div className="text-[max(10.5px,0.8vh)] text-muthur-secondary opacity-45 tracking-widest">CURRENT</div>
              <div className={`text-[5vh] text-muthur-primary font-display tracking-widest`}>{cardLabel(current)}</div>
              <div className="text-[max(10.5px,0.9vh)] text-muthur-secondary opacity-50">RANK {current.rank}</div>
            </div>
            <div className={`border border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.1)] bg-[rgba(var(--color-r),var(--color-g),var(--color-b),0.025)] flex flex-col items-center justify-center min-h-0`}>
              <div className="text-[max(10.5px,0.8vh)] text-muthur-secondary opacity-45 tracking-widest">PREVIOUS</div>
              <div className={`text-[3.5vh] text-muthur-secondary opacity-70 font-display tracking-widest`}>{lastCard ? cardLabel(lastCard) : 'NONE'}</div>
              <div className="text-[max(10.5px,0.9vh)] text-muthur-secondary opacity-35">LOCAL DECK</div>
            </div>
          </div>
          <div className="grid grid-cols-3 gap-[0.7vh]">
            <button onClick={() => predict('hi')} className={`h-[5vh] border border-muthur-primary text-muthur-primary tracking-widest text-[max(10.5px,1vh)]`}>HIGHER [H]</button>
            <button onClick={() => predict('eq')} className={`h-[5vh] border border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.28)] text-muthur-secondary tracking-widest text-[max(10.5px,1vh)]`}>EQUAL [E]</button>
            <button onClick={() => predict('lo')} className={`h-[5vh] border border-muthur-accent text-muthur-accent tracking-widest text-[max(10.5px,1vh)]`}>LOWER [L]</button>
          </div>
        </div>
        <div className="border border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.12)] p-[1.2vh] min-w-0 flex flex-col justify-between">
          <div className="grid grid-cols-2 gap-[0.6vh]">
            <Metric label="STATE" value={status} />
            <Metric label="ROUND" value={String(round)} />
            <Metric label="SCORE" value={String(score)} />
            <Metric label="STREAK" value={String(streak)} />
          </div>
          <div className="h-[0.7vh] bg-[rgba(var(--color-r),var(--color-g),var(--color-b),0.08)] overflow-hidden my-[1vh]">
            <div className="h-full bg-muthur-primary transition-all" style={{ width: `${Math.max(3, (deck.length / 47) * 100)}%` }} />
          </div>
          <Metric label="DECK" value={`${deck.length} CARDS`} />
          <button onClick={reset} className="h-[4vh] border border-muthur-primary text-muthur-primary tracking-widest text-[max(10.5px,1.1vh)] mt-[0.8vh]">
            SHUFFLE [S]
          </button>
          <button
            onClick={() => setShowTutorial(true)}
            className="mt-[0.8vh] h-[3vh] border border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.25)] text-muthur-secondary tracking-widest text-[max(10.5px,0.9vh)] hover:border-muthur-primary transition-colors"
          >
            HELP
          </button>
        </div>
      </div>
    </div>
  );
}
