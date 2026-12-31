import { useEffect, useRef, useState } from 'react';
import NativeBrowserView from '../NativeBrowserView';
import { playSound } from '../../audio';
import { resolveAddress } from '../../core/webText';
import type { Bookmark } from '../../theme';

const HOME = 'muthur://manual';

const BAR_BUTTON =
  'px-3 py-1.5 text-sm border border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.3)] text-muthur-primary hover:bg-[rgba(var(--color-r),var(--color-g),var(--color-b),0.1)] disabled:opacity-25 rounded-xs font-mono tracking-wider';

interface BrowserTabProps {
  active: boolean;
  bookmarks: Bookmark[];
  address?: string;
  onAddress: (url: string) => void;
}

/** One web tab: its own address bar, page and history. */
export default function BrowserTab({ active, bookmarks, address = '', onAddress }: BrowserTabProps) {
  const [history, setHistory] = useState(() => [resolveAddress(address, HOME)]);
  const [index, setIndex] = useState(0);
  const [reloads, setReloads] = useState(0);
  // What is being typed. The page only changes on Enter or GO.
  const [draft, setDraft] = useState(history[0] === HOME ? '' : history[0]);
  const url = history[index];
  const addressRef = useRef<HTMLInputElement>(null);
  // A reopened tab loads its page when it is looked at, so starting MUTHUR
  // does not contact every site that was open.
  const [seen, setSeen] = useState(active);

  useEffect(() => {
    if (active) setSeen(true);
  }, [active]);

  useEffect(() => {
    onAddress(url);
  }, [url]);

  // Ready to type at once in a new tab.
  useEffect(() => {
    if (!address) addressRef.current?.focus();
  }, [address]);

  const navigate = (input: string) => {
    const target = resolveAddress(input, HOME);
    playSound('folder', 0.08);
    addressRef.current?.blur();
    setDraft(target);
    if (target === url) {
      setReloads((count) => count + 1);
      return;
    }
    setHistory([...history.slice(0, index + 1), target]);
    setIndex(index + 1);
  };

  const step = (offset: number) => {
    playSound('folder', 0.08);
    setIndex(index + offset);
    setDraft(history[index + offset]);
  };

  return (
    <div className="h-full flex flex-col overflow-hidden min-h-0">
      <div className="flex gap-2 px-3 py-2 border-b border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.15)] shrink-0 relative z-10 bg-[rgba(5,8,13,0.95)]">
        <button type="button" aria-label="Back" disabled={index === 0} onClick={() => step(-1)} className={BAR_BUTTON}>&lt;</button>
        <button type="button" aria-label="Forward" disabled={index === history.length - 1} onClick={() => step(1)} className={BAR_BUTTON}>&gt;</button>
        <input
          ref={addressRef}
          type="text"
          aria-label="Address"
          value={draft}
          onChange={(event) => setDraft(event.target.value)}
          // The first click selects the whole address, the next one places the
          // cursor. Selecting on focus alone is undone when the button goes up.
          onMouseDown={(event) => {
            if (document.activeElement === event.currentTarget) return;
            event.preventDefault();
            event.currentTarget.select();
          }}
          onKeyDown={(event) => event.key === 'Enter' && navigate(draft)}
          placeholder="URL or search..."
          className="flex-1 min-w-0 bg-[rgba(var(--color-r),var(--color-g),var(--color-b),0.03)] border border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.25)] rounded-xs px-3 py-1.5 text-sm text-muthur-primary font-mono focus:outline-hidden focus:border-muthur-primary"
        />
        <button type="button" onClick={() => navigate(draft)} className={BAR_BUTTON}>GO</button>
      </div>
      <div className="flex gap-1 px-3 py-1 border-b border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.08)] shrink-0 overflow-x-auto scrollbar-thin">
        {bookmarks.slice(0, 8).map((bookmark) => (
          <button
            type="button"
            key={bookmark.id}
            onClick={() => navigate(bookmark.url)}
            className="shrink-0 px-2 py-0.5 text-[11px] border border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.16)] text-muthur-secondary opacity-70 hover:opacity-100 hover:border-muthur-primary tracking-wider"
            title={bookmark.url}
          >
            {bookmark.label}
          </button>
        ))}
      </div>
      {seen && <NativeBrowserView key={reloads} url={url} onNavigate={navigate} />}
    </div>
  );
}
