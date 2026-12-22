import { useState } from 'react';
import { SHORTCUTS } from '../../core/shortcuts';
import type { InterfaceSettings } from '../../theme';
import { KeyboardIcon, StorageIcon } from '../SystemIcons';
import { Button, INPUT, Section } from './ui';

function Remove({ label, onClick }: { label: string; onClick: () => void }) {
  return (
    <button type="button" aria-label={`Remove ${label}`} onClick={onClick} className="shrink-0 px-[0.4em] text-muthur-secondary opacity-50 hover:opacity-100 hover:text-muthur-accent">x</button>
  );
}

/** Notes, bookmarks and the keyboard reference. */
export default function NotesTab({ settings, onSettingsChange }: { settings: InterfaceSettings; onSettingsChange: (patch: Partial<InterfaceSettings>) => void }) {
  const [note, setNote] = useState('');
  const [label, setLabel] = useState('');
  const [url, setUrl] = useState('');
  const { bookmarks, missionLog } = settings;

  const addNote = () => {
    if (!note.trim()) return;
    onSettingsChange({ missionLog: [...missionLog, { id: `mission-${Date.now()}`, text: note.trim(), done: false }].slice(-20) });
    setNote('');
  };
  const addBookmark = () => {
    if (!label.trim() || !url.trim()) return;
    onSettingsChange({ bookmarks: [...bookmarks, { id: `bookmark-${Date.now()}`, label: label.trim(), url: url.trim() }].slice(-8) });
    setLabel('');
    setUrl('');
  };
  const onEnter = (action: () => void) => (event: React.KeyboardEvent) => event.key === 'Enter' && action();

  return (
    <div className="grid grid-cols-2 gap-[1.4em]">
      <div className="flex flex-col gap-[1.2em] min-w-0">
        <Section title="MISSION LOG">
          {missionLog.map((item) => (
            <div key={item.id} className="flex items-start gap-[0.4em]">
              <button
                type="button"
                aria-pressed={item.done}
                onClick={() => onSettingsChange({ missionLog: missionLog.map((other) => (other.id === item.id ? { ...other, done: !other.done } : other)) })}
                className="flex-1 min-w-0 text-left flex gap-[0.6em] text-muthur-secondary"
              >
                <span className="text-muthur-primary shrink-0">{item.done ? '[x]' : '[ ]'}</span>
                <span className={item.done ? 'line-through opacity-50' : ''}>{item.text}</span>
              </button>
              <Remove label={item.text} onClick={() => onSettingsChange({ missionLog: missionLog.filter((other) => other.id !== item.id) })} />
            </div>
          ))}
          <div className="flex gap-[0.5em]">
            <input aria-label="New log entry" value={note} placeholder="New entry" onChange={(event) => setNote(event.target.value)} onKeyDown={onEnter(addNote)} className={INPUT} />
            <Button primary onClick={addNote}>ADD</Button>
          </div>
        </Section>
        <Section icon={<StorageIcon size={14} />} title="WEB BOOKMARKS">
          {bookmarks.map((bookmark) => (
            <div key={bookmark.id} className="flex items-baseline gap-[0.6em]">
              <span className="text-muthur-primary shrink-0">{bookmark.label}</span>
              <span className="flex-1 min-w-0 truncate text-[0.9em] text-muthur-secondary opacity-70">{bookmark.url}</span>
              <Remove label={bookmark.label} onClick={() => onSettingsChange({ bookmarks: bookmarks.filter((other) => other.id !== bookmark.id) })} />
            </div>
          ))}
          <div className="grid grid-cols-[7em_1fr_auto] gap-[0.5em]">
            <input aria-label="Bookmark name" value={label} placeholder="Name" onChange={(event) => setLabel(event.target.value)} onKeyDown={onEnter(addBookmark)} className={INPUT} />
            <input aria-label="Bookmark address" value={url} placeholder="https://" onChange={(event) => setUrl(event.target.value)} onKeyDown={onEnter(addBookmark)} className={INPUT} />
            <Button primary onClick={addBookmark}>ADD</Button>
          </div>
        </Section>
      </div>
      <Section icon={<KeyboardIcon size={14} />} title="KEYBOARD SHORTCUTS">
        <dl className="grid grid-cols-[auto_1fr] gap-x-[1.2em] gap-y-[0.45em]">
          {SHORTCUTS.map(({ keys, label: action }) => (
            <div key={keys} className="contents">
              <dt className="text-muthur-primary whitespace-nowrap">{keys}</dt>
              <dd className="text-muthur-secondary">{action}</dd>
            </div>
          ))}
        </dl>
      </Section>
    </div>
  );
}
