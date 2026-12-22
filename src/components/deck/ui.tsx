import type { ReactNode } from 'react';
import { playSound } from '../../audio';

// Building blocks of the settings deck. Text is sized in em from .deck, which
// keeps it readable on small screens.

export const FRAME = 'border border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.16)]';
const HOVER = 'hover:border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.45)] transition-colors';

export function Section({ icon, title, children, className = '' }: { icon?: ReactNode; title: string; children: ReactNode; className?: string }) {
  return (
    <section className={`min-w-0 flex flex-col gap-[0.6em] ${className}`}>
      <h3 className="flex items-center gap-[0.5em] text-[1em] tracking-[0.2em] opacity-85 panel-header-bracket border-t border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.15)] pt-[0.5em]">
        {icon}
        {title}
      </h3>
      {children}
    </section>
  );
}

/** A selectable card. */
export function Choice({ active = false, title, body, onClick, children }: { active?: boolean; title: string; body?: string; onClick: () => void; children?: ReactNode }) {
  return (
    <button
      type="button"
      aria-pressed={active}
      onClick={() => {
        onClick();
        playSound('switch', 0.08);
      }}
      className={`text-left px-[0.7em] py-[0.5em] min-w-0 ${
        active ? 'border border-muthur-primary bg-[rgba(var(--color-r),var(--color-g),var(--color-b),0.1)]' : `${FRAME} ${HOVER}`
      }`}
    >
      <span className="flex items-center justify-between gap-[0.6em]">
        <span className="text-[1em] tracking-wider text-muthur-primary truncate">{title}</span>
        {children}
      </span>
      {body && <span className="block text-[0.88em] leading-snug text-muthur-secondary opacity-75">{body}</span>}
    </button>
  );
}

export function Switch({ on, title, body, onClick }: { on: boolean; title: string; body?: string; onClick: () => void }) {
  return (
    <Choice active={on} title={title} body={body} onClick={onClick}>
      <span className={`text-[0.85em] shrink-0 ${on ? 'text-muthur-primary' : 'text-muthur-secondary opacity-60'}`}>{on ? 'ON' : 'OFF'}</span>
    </Choice>
  );
}

export function Button({ children, onClick, disabled, primary, title }: { children: ReactNode; onClick: () => void; disabled?: boolean; primary?: boolean; title?: string }) {
  return (
    <button
      type="button"
      title={title}
      disabled={disabled}
      onClick={onClick}
      className={`px-[0.9em] py-[0.35em] text-[0.95em] tracking-wider whitespace-nowrap disabled:opacity-30 ${
        primary ? 'border border-muthur-primary text-muthur-primary hover:bg-[rgba(var(--color-r),var(--color-g),var(--color-b),0.12)]' : `${FRAME} ${HOVER} text-muthur-secondary`
      }`}
    >
      {children}
    </button>
  );
}

export function Slider({ label, value, shown, min, max, step, onChange }: { label: string; value: number; shown?: string; min: number; max: number; step: number; onChange: (value: number) => void }) {
  return (
    <label className="block text-[0.95em] text-muthur-secondary">
      <span className="flex justify-between mb-[0.2em]">
        <span className="opacity-80">{label}</span>
        <span className="text-muthur-primary tabular-nums">{shown ?? `${Math.round(value)}%`}</span>
      </span>
      <input
        type="range"
        min={min}
        max={max}
        step={step}
        value={value}
        onChange={(event) => onChange(Number(event.target.value))}
        onPointerUp={() => playSound('scroll', 0.08)}
        className="deck-slider"
      />
    </label>
  );
}

export const INPUT = `min-w-0 w-full bg-transparent ${FRAME} px-[0.6em] py-[0.35em] text-[1em] text-muthur-primary focus:outline-none focus:border-muthur-primary placeholder:text-[var(--color-text)] placeholder:opacity-40`;

export function TextField({ label, value, placeholder, onChange }: { label: string; value: string; placeholder?: string; onChange: (value: string) => void }) {
  return (
    <label className="grid grid-cols-[7em_1fr] items-center gap-[0.6em] text-[0.95em] text-muthur-secondary">
      <span className="opacity-80">{label}</span>
      <input value={value} placeholder={placeholder} onChange={(event) => onChange(event.target.value)} className={INPUT} />
    </label>
  );
}

export function Fact({ label, value }: { label: string; value: string }) {
  return (
    <div className={`${FRAME} px-[0.7em] py-[0.4em] min-w-0`}>
      <div className="text-[0.82em] tracking-wider text-muthur-secondary opacity-65">{label}</div>
      <div className="text-[1em] text-muthur-primary truncate" title={value}>{value}</div>
    </div>
  );
}

export function Note({ children }: { children: ReactNode }) {
  return <p className="text-[0.9em] leading-relaxed text-muthur-secondary opacity-75">{children}</p>;
}
