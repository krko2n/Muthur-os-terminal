import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { SectorTactics, SignalLock, VoidCards, type GameId } from '../games';

const GAMES: Record<GameId, typeof SignalLock> = {
  'signal-lock': SignalLock,
  'sector-tactics': SectorTactics,
  'void-cards': VoidCards,
};

const BUTTON =
  'px-3 py-1 text-[11px] border border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.3)] text-muthur-secondary hover:text-muthur-primary hover:border-muthur-primary transition-colors font-mono tracking-wider';

interface GameTabProps {
  active: boolean;
  gameId: GameId;
  name: string;
  onClose: () => void;
}

export default function GameTab({ active, gameId, name, onClose }: GameTabProps) {
  const [fullscreen, setFullscreen] = useState(false);
  // The game lives in its own element that moves between the tab and the
  // full-screen layer, so switching never restarts it.
  const [stage] = useState(() => {
    const element = document.createElement('div');
    element.className = 'w-full h-full';
    return element;
  });
  const tabSlot = useRef<HTMLDivElement>(null);
  const fullSlot = useRef<HTMLDivElement>(null);
  const Game = GAMES[gameId];

  useLayoutEffect(() => {
    (fullscreen ? fullSlot : tabSlot).current?.appendChild(stage);
  }, [fullscreen, stage]);

  useEffect(() => {
    if (!fullscreen) return;
    const leave = (event: KeyboardEvent) => {
      if (event.key === 'Escape') setFullscreen(false);
    };
    window.addEventListener('keydown', leave);
    return () => window.removeEventListener('keydown', leave);
  }, [fullscreen]);

  return (
    <div className="h-full flex flex-col">
      <div className="flex justify-end px-3 py-1 border-b border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.08)] shrink-0 bg-[rgba(5,8,13,0.9)]">
        <button type="button" onClick={() => setFullscreen(true)} className={BUTTON}>FULLSCREEN</button>
      </div>
      <div ref={tabSlot} className="flex-1 min-h-0 overflow-hidden" />
      {createPortal(<Game active={active} />, stage)}
      {fullscreen && createPortal(
        <div className="fixed inset-0 z-[9500] bg-[var(--color-bg)] flex flex-col">
          <div className="flex items-center justify-between px-4 py-2 border-b border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.15)]">
            <span className="text-[12px] font-mono tracking-widest text-muthur-primary">{name}</span>
            <div className="flex gap-2">
              <button type="button" onClick={() => setFullscreen(false)} className={BUTTON}>EXIT FULLSCREEN (ESC)</button>
              <button type="button" onClick={onClose} className={BUTTON}>CLOSE</button>
            </div>
          </div>
          <div ref={fullSlot} className="flex-1 min-h-0 overflow-hidden" />
        </div>,
        document.body,
      )}
    </div>
  );
}
