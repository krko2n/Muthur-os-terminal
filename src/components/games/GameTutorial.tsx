import { useCallback, useEffect, useRef } from 'react';
import { playSound } from '../../audio';

export interface GameTutorial {
  name: string;
  objective: string;
  controls: Array<{ key: string; action: string }>;
}

// Shown once per game until the app restarts.
const seenTutorials = new Set<string>();

export function isTutorialSeen(tutorial: GameTutorial) {
  return seenTutorials.has(tutorial.name);
}

export function Metric({ label, value }: { label: string; value: string }) {
  return (
    <div className="border border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.1)] px-[0.6vh] py-[0.45vh] min-w-0">
      <div className="text-[max(10.5px,0.8vh)] tracking-wider text-muthur-secondary opacity-55">{label}</div>
      <div className="text-[max(10.5px,1.08vh)] tracking-wider text-muthur-primary truncate">{value}</div>
    </div>
  );
}

export function TutorialOverlay({ tutorial, onDismiss }: { tutorial: GameTutorial; onDismiss: () => void }) {
  const overlayRef = useRef<HTMLDivElement>(null);

  const dismiss = useCallback(() => {
    seenTutorials.add(tutorial.name);
    onDismiss();
    playSound('switch', 0.06);
  }, [onDismiss, tutorial.name]);

  useEffect(() => {
    overlayRef.current?.focus();
  }, []);

  return (
    <div
      ref={overlayRef}
      tabIndex={-1}
      onClick={dismiss}
      // On the overlay, not on window: a game waiting in a background tab must
      // not swallow keys typed into a shell.
      onKeyDown={(event) => {
        event.preventDefault();
        dismiss();
      }}
      className="absolute inset-0 z-50 flex items-center justify-center outline-hidden"
      style={{
        background: 'rgba(2, 4, 8, 0.92)',
        backdropFilter: 'blur(2px)',
      }}
    >
      <div
        className="border p-[2vh] max-w-[42vh] w-full"
        style={{
          borderColor: 'var(--color-accent)',
          background: 'rgba(5, 8, 13, 0.96)',
          boxShadow: '0 0 18px rgba(var(--color-r, 0), var(--color-g, 255), var(--color-b, 65), 0.15), inset 0 0 30px rgba(0,0,0,0.5)',
        }}
      >
        <div
          className="text-[1.4vh] tracking-[0.3em] font-display mb-[0.8vh] pb-[0.6vh] border-b"
          style={{ color: 'var(--color-accent)', borderColor: 'rgba(var(--color-r, 0), var(--color-g, 255), var(--color-b, 65), 0.25)' }}
        >
          HOW TO PLAY
        </div>
        <div className="text-[max(10.5px,1.3vh)] tracking-widest font-display mb-[1vh]" style={{ color: 'var(--color-accent)' }}>
          {tutorial.name}
        </div>
        <div className="text-[max(10.5px,1vh)] leading-relaxed mb-[1.2vh] opacity-80" style={{ color: 'var(--color-text, #b8c4b0)' }}>
          {tutorial.objective}
        </div>
        <div className="text-[max(10.5px,0.9vh)] tracking-widest mb-[0.8vh] opacity-60" style={{ color: 'var(--color-accent)' }}>
          CONTROLS
        </div>
        <div className="space-y-[0.5vh] mb-[1.5vh]">
          {tutorial.controls.map((control) => (
            <div key={control.key} className="grid grid-cols-[11vh_1fr] gap-[1vh] items-start">
              <span
                className="text-[max(10.5px,0.9vh)] tracking-wider px-[0.5vh] py-[0.2vh] border text-center"
                style={{
                  borderColor: 'rgba(var(--color-r, 0), var(--color-g, 255), var(--color-b, 65), 0.3)',
                  color: 'var(--color-accent)',
                }}
              >
                {control.key}
              </span>
              <span className="text-[max(10.5px,0.88vh)] opacity-70" style={{ color: 'var(--color-text, #b8c4b0)' }}>
                {control.action}
              </span>
            </div>
          ))}
        </div>
        <div
          className="text-[max(10.5px,0.95vh)] tracking-widest text-center py-[0.8vh] border animate-pulse"
          style={{
            borderColor: 'rgba(var(--color-r, 0), var(--color-g, 255), var(--color-b, 65), 0.25)',
            color: 'var(--color-accent)',
          }}
        >
          PRESS ANY KEY OR CLICK TO START
        </div>
      </div>
    </div>
  );
}
