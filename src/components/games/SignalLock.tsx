import { useEffect, useMemo, useRef, useState } from 'react';
import { playSound } from '../../audio';
import { isTutorialSeen, Metric, TutorialOverlay, type GameTutorial } from './GameTutorial';
import { recordScore } from './scores';
import { useGameKeys } from './useGameKeys';

interface SignalLockProps {
  /** The game's tab is on screen, so it gets the keyboard. */
  active: boolean;
}

const TUTORIAL: GameTutorial = {
  name: 'SIGNAL LOCK',
  objective: 'Hit the sweep exactly when it lands on the red target cell to score points within 30 seconds.',
  controls: [
    { key: 'SPACE', action: 'Start the game, then lock the signal' },
    { key: 'CLICK', action: 'A click on any cell does the same' },
    { key: 'TIMING', action: 'The bright cell moves across 9 cells: hit it on the red target' },
  ],
};

export default function SignalLock({ active }: SignalLockProps) {
  const [showTutorial, setShowTutorial] = useState(() => !isTutorialSeen(TUTORIAL));
  const [running, setRunning] = useState(false);
  const [sweep, setSweep] = useState(0);
  const [target, setTarget] = useState(4);
  const [score, setScore] = useState(0);
  const [timeLeft, setTimeLeft] = useState(30);
  const [status, setStatus] = useState('ARMED');

  const targetSeed = useMemo(() => [1, 7, 3, 8, 0, 5, 2, 6, 4], []);

  // The sweep has its own pace; the clock counts real seconds.
  useEffect(() => {
    if (!running) return;
    const sweepTimer = window.setInterval(() => setSweep((prev) => (prev + 1) % 9), 450);
    const clock = window.setInterval(() => setTimeLeft((prev) => Math.max(0, prev - 1)), 1000);
    return () => {
      window.clearInterval(sweepTimer);
      window.clearInterval(clock);
    };
  }, [running]);

  const scoreRef = useRef(0);
  scoreRef.current = score;
  useEffect(() => {
    if (!running || timeLeft > 0) return;
    setRunning(false);
    setStatus('COMPLETE');
    recordScore('signal', { score: scoreRef.current, newGame: true });
    playSound('granted', 0.12);
  }, [running, timeLeft]);

  const reset = () => {
    setRunning(true);
    setSweep(0);
    setTarget(targetSeed[Math.floor(Math.random() * targetSeed.length)]);
    setScore(0);
    setTimeLeft(30);
    setStatus('TRACKING');
    playSound('thrust', 0.08);
  };

  const lock = () => {
    if (!running) {
      reset();
      return;
    }

    const rawDistance = Math.abs(sweep - target);
    const distance = Math.min(rawDistance, 9 - rawDistance);
    if (distance === 0) {
      setScore((prev) => prev + 100);
      setStatus('LOCK');
      playSound('game', 0.14);
    } else if (distance === 1) {
      setScore((prev) => prev + 35);
      setStatus('PARTIAL');
      playSound('scan', 0.08);
    } else {
      setScore((prev) => Math.max(0, prev - 20));
      setStatus('MISS');
      playSound('error', 0.08);
    }
    setTarget(targetSeed[Math.floor(Math.random() * targetSeed.length)]);
  };

  useGameKeys(active && !showTutorial, { ' ': lock });

  return (
    <div className={`relative flex flex-col items-center justify-center w-full h-full p-[3vh]`}>
      {showTutorial && <TutorialOverlay tutorial={TUTORIAL} onDismiss={() => setShowTutorial(false)} />}

      <div className="text-[1.6vh] tracking-[0.3em] font-display mb-[2vh] text-muthur-primary opacity-80">
        SIGNAL LOCK
      </div>

      <div className={`grid grid-cols-[1fr_0.6fr] gap-[3vh] max-w-[80vh] w-full flex-1 min-h-0`}>
        <div className={`grid grid-cols-3 grid-rows-3 gap-[0.8vh] min-h-0 max-h-[50vh]`}>
          {Array.from({ length: 9 }, (_, index) => {
            const isSweep = index === sweep;
            const isTarget = index === target;
            return (
              <button
                key={index}
                onClick={lock}
                className={`border transition-all min-h-0 ${
                  isSweep
                    ? 'bg-muthur-primary border-muthur-primary'
                    : isTarget
                    ? 'border-muthur-accent bg-[rgba(255,59,83,0.16)]'
                    : 'border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.12)] bg-[rgba(var(--color-r),var(--color-g),var(--color-b),0.03)]'
                }`}
              />
            );
          })}
        </div>
        <div className="border border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.12)] p-[1.2vh] min-w-0 flex flex-col justify-between">
          <div className="grid grid-cols-2 gap-[0.6vh]">
            <Metric label="STATE" value={status} />
            <Metric label="TIME" value={`${timeLeft}s`} />
            <Metric label="SCORE" value={String(score)} />
            <Metric label="TARGET" value={String(target + 1)} />
          </div>
          <div className="h-[0.7vh] bg-[rgba(var(--color-r),var(--color-g),var(--color-b),0.08)] overflow-hidden my-[1vh]">
            <div className="h-full bg-muthur-primary transition-all" style={{ width: `${(timeLeft / 30) * 100}%` }} />
          </div>
          <button onClick={running ? lock : reset} className="h-[4vh] border border-muthur-primary text-muthur-primary tracking-widest text-[max(10.5px,1.1vh)]">
            {running ? 'LOCK [SPACE]' : 'START [SPACE]'}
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
