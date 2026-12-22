import { useCallback, useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { FileSystemIcon } from './SystemIcons';
import { playSound } from '../audio';
import { formatBytes, statusLevel } from '../core/metrics';
import { useShortcuts } from '../hooks/useShortcuts';
import { GameId, GAME_REGISTRY, VIRTUAL_GAMES_PATH } from './games';

interface FileEntry {
  name: string;
  path: string;
  is_dir: boolean;
  size: number;
  modified: number;
}

function FileIcon({ type }: { type: string }) {
  const props = { viewBox: "0 0 24 24", fill: "none", stroke: "currentColor", strokeWidth: 1.5, className: "w-full h-full" };

  switch (type) {
    case 'dir':
      return <svg {...props}><path d="M3 7v10a2 2 0 002 2h14a2 2 0 002-2V9a2 2 0 00-2-2h-6l-2-2H5a2 2 0 00-2 2z"/></svg>;
    case 'dir-games':
      return <svg {...props}><path d="M3 7v10a2 2 0 002 2h14a2 2 0 002-2V9a2 2 0 00-2-2h-6l-2-2H5a2 2 0 00-2 2z"/><circle cx="12" cy="14" r="3" strokeWidth="1"/><line x1="12" y1="11" x2="12" y2="17" strokeWidth="0.8"/><line x1="9" y1="14" x2="15" y2="14" strokeWidth="0.8"/></svg>;
    case 'game-signal':
      return <svg {...props}><circle cx="12" cy="12" r="9"/><line x1="12" y1="3" x2="12" y2="7"/><line x1="12" y1="17" x2="12" y2="21"/><line x1="3" y1="12" x2="7" y2="12"/><line x1="17" y1="12" x2="21" y2="12"/><circle cx="12" cy="12" r="3"/></svg>;
    case 'game-tactics':
      return <svg {...props}><rect x="3" y="3" width="18" height="18" rx="1"/><line x1="3" y1="9" x2="21" y2="9"/><line x1="3" y1="15" x2="21" y2="15"/><line x1="9" y1="3" x2="9" y2="21"/><line x1="15" y1="3" x2="15" y2="21"/></svg>;
    case 'game-cards':
      return <svg {...props}><rect x="4" y="2" width="12" height="16" rx="2"/><rect x="8" y="6" width="12" height="16" rx="2"/><line x1="11" y1="10" x2="17" y2="10" strokeWidth="0.8"/><line x1="14" y1="7" x2="14" y2="13" strokeWidth="0.8"/></svg>;
    case 'ts':
      return <svg {...props}><rect x="3" y="3" width="18" height="18" rx="2"/><text x="12" y="15" textAnchor="middle" fontSize="7" fill="currentColor" stroke="none">TS</text></svg>;
    case 'js':
      return <svg {...props}><rect x="3" y="3" width="18" height="18" rx="2"/><text x="12" y="15" textAnchor="middle" fontSize="7" fill="currentColor" stroke="none">JS</text></svg>;
    case 'json':
      return <svg {...props}><rect x="3" y="3" width="18" height="18" rx="2"/><text x="12" y="15" textAnchor="middle" fontSize="6" fill="currentColor" stroke="none">{'{}'}</text></svg>;
    case 'rs':
      return <svg {...props}><circle cx="12" cy="12" r="9"/><text x="12" y="15" textAnchor="middle" fontSize="7" fill="currentColor" stroke="none">Rs</text></svg>;
    case 'toml':
    case 'yaml':
      return <svg {...props}><rect x="3" y="3" width="18" height="18" rx="2"/><line x1="7" y1="8" x2="17" y2="8"/><line x1="7" y1="12" x2="14" y2="12"/><line x1="7" y1="16" x2="11" y2="16"/></svg>;
    case 'md':
      return <svg {...props}><rect x="3" y="3" width="18" height="18" rx="2"/><text x="12" y="15" textAnchor="middle" fontSize="6" fill="currentColor" stroke="none">MD</text></svg>;
    case 'sh':
      return <svg {...props}><rect x="3" y="3" width="18" height="18" rx="2"/><polyline points="7,8 10,12 7,16"/><line x1="12" y1="16" x2="17" y2="16"/></svg>;
    case 'html':
      return <svg {...props}><polyline points="7,7 3,12 7,17"/><polyline points="17,7 21,12 17,17"/><line x1="14" y1="4" x2="10" y2="20"/></svg>;
    case 'css':
      return <svg {...props}><rect x="3" y="3" width="18" height="18" rx="2"/><text x="12" y="15" textAnchor="middle" fontSize="6" fill="currentColor" stroke="none">CSS</text></svg>;
    case 'png':
    case 'jpg':
    case 'svg':
      return <svg {...props}><rect x="3" y="3" width="18" height="18" rx="2"/><circle cx="8" cy="8" r="2"/><path d="M21 15l-5-5L5 21"/></svg>;
    case 'lock':
      return <svg {...props}><rect x="3" y="11" width="18" height="11" rx="2"/><path d="M7 11V7a5 5 0 0110 0v4"/></svg>;
    case 'up':
      return <svg {...props}><path d="M12 19V6M6 12l6-6 6 6"/></svg>;
    default:
      return <svg {...props}><path d="M14 2H6a2 2 0 00-2 2v16a2 2 0 002 2h12a2 2 0 002-2V8z"/><polyline points="14,2 14,8 20,8"/></svg>;
  }
}

function getIconType(entry: FileEntry): string {
  if (entry.is_dir) {
    if (entry.name === 'games' && entry.path === VIRTUAL_GAMES_PATH) return 'dir-games';
    return 'dir';
  }
  const ext = entry.name.split('.').pop()?.toLowerCase() || '';
  if (ext === 'game') {
    if (entry.name.startsWith('signal')) return 'game-signal';
    if (entry.name.startsWith('sector')) return 'game-tactics';
    if (entry.name.startsWith('void')) return 'game-cards';
    return 'game-signal';
  }
  if (entry.name.includes('lock') && ext !== 'game') return 'lock';
  return ext;
}

interface DiskUsage {
  mount_point: string;
  used_percent: number;
}

const SHOW_HIDDEN_KEY = 'muthur-files-show-hidden';

function gamesFolder(): FileEntry {
  return { name: 'games', path: VIRTUAL_GAMES_PATH, is_dir: true, size: 0, modified: 0 };
}

function gameFiles(): FileEntry[] {
  return GAME_REGISTRY.map((game) => ({
    name: game.filename,
    path: `${VIRTUAL_GAMES_PATH}/${game.filename}`,
    is_dir: false,
    size: 0,
    modified: 0,
  }));
}

function sortEntries(entries: FileEntry[]) {
  return [...entries].sort((a, b) => Number(b.is_dir) - Number(a.is_dir)
    || a.name.localeCompare(b.name, undefined, { numeric: true, sensitivity: 'base' }));
}

export default function FileExplorer() {
  const [home, setHome] = useState('');
  const [path, setPath] = useState('');
  const [entries, setEntries] = useState<FileEntry[]>([]);
  const [problem, setProblem] = useState('');
  const [listView, setListView] = useState(false);
  const [showHidden, setShowHidden] = useState(() => localStorage.getItem(SHOW_HIDDEN_KEY) === '1');
  const [disk, setDisk] = useState<DiskUsage | null>(null);
  // Only the newest request may fill the panel: folders load at different speeds.
  const request = useRef(0);

  const load = useCallback(async (target: string) => {
    const id = ++request.current;
    setPath(target);
    if (target === VIRTUAL_GAMES_PATH) {
      setEntries(gameFiles());
      setProblem('');
      setDisk(null);
      return;
    }
    try {
      const listed = await invoke<FileEntry[]>('list_directory', { path: target, showHidden });
      if (request.current !== id) return;
      const withGames = target === home && !listed.some((entry) => entry.name === 'games');
      setEntries(sortEntries(withGames ? [...listed, gamesFolder()] : listed));
      setProblem('');
    } catch (error) {
      if (request.current !== id) return;
      setEntries([]);
      setProblem(String(error));
    }
    const stats = await invoke<{ disk?: DiskUsage[] }>('get_system_stats').catch(() => null);
    if (request.current !== id) return;
    const inside = (mount: string) => target === mount || target.startsWith(mount.endsWith('/') ? mount : `${mount}/`);
    setDisk((stats?.disk ?? [])
      .filter((volume) => inside(volume.mount_point))
      .sort((a, b) => b.mount_point.length - a.mount_point.length)[0] ?? null);
  }, [home, showHidden]);

  useEffect(() => {
    invoke<{ home: string }>('get_session_info')
      .then((info) => {
        setHome(info.home);
        setPath((current) => current || info.home);
      })
      .catch((error) => setProblem(String(error)));
  }, []);

  // Runs once the home folder is known and again when hidden files are toggled.
  const pathRef = useRef(path);
  pathRef.current = path;
  useEffect(() => {
    if (home) void load(pathRef.current || home);
  }, [home, load]);

  // Follow the active shell.
  useEffect(() => {
    const follow = (event: Event) => {
      const cwd = (event as CustomEvent).detail;
      if (typeof cwd === 'string' && cwd && cwd !== pathRef.current) void load(cwd);
    };
    window.addEventListener('cwd-change', follow);
    return () => window.removeEventListener('cwd-change', follow);
  }, [load]);

  useShortcuts({ 'file-view': () => setListView((prev) => !prev) });

  const toggleHidden = () => {
    localStorage.setItem(SHOW_HIDDEN_KEY, showHidden ? '0' : '1');
    setShowHidden(!showHidden);
    playSound('switch', 0.08);
  };

  const openFolder = (target: string) => {
    void load(target);
    playSound('folder', 0.12);
    if (target !== VIRTUAL_GAMES_PATH) window.dispatchEvent(new CustomEvent('fs-cd', { detail: target }));
  };

  const openEntry = (entry: FileEntry) => {
    if (entry.is_dir) {
      openFolder(entry.path);
    } else if (entry.path.startsWith(`${VIRTUAL_GAMES_PATH}/`)) {
      window.dispatchEvent(new CustomEvent('open-game', { detail: entry.name.replace('.game', '') as GameId }));
    } else {
      window.dispatchEvent(new CustomEvent('open-file', { detail: entry.path }));
      playSound('expand', 0.12);
    }
  };

  const goUp = () => {
    if (path === VIRTUAL_GAMES_PATH) openFolder(home);
    else if (path !== '/') openFolder(path.slice(0, path.lastIndexOf('/')) || '/');
  };

  const shownPath = home && (path === home || path.startsWith(`${home}/`)) ? `~${path.slice(home.length)}` : path;
  const items = path === '/' ? entries : [PARENT, ...entries];

  return (
    <div className="h-full flex flex-col">
      <div className="flex items-center justify-between gap-[1vh] px-[1vh] py-[0.4vh] border-b border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.15)] shrink-0">
        <span className="text-[max(10.5px,1.3vh)] tracking-widest opacity-70 flex items-center gap-[0.5vh] shrink-0">
          <FileSystemIcon size={14} />
          FILE MANAGER
        </span>
        {/* The end of a path says where you are, so cut the start. */}
        <span className="text-[max(10.5px,1.2vh)] text-muthur-secondary opacity-75 truncate flex-1 text-right" style={{ direction: 'rtl' }} title={path}>
          <bdi>{shownPath}</bdi>
        </span>
        <div className="flex gap-[0.5vh] shrink-0">
          <HeaderButton label="HIDDEN" active={showHidden} title="Show files that start with a dot" onClick={toggleHidden} />
          <HeaderButton label={listView ? 'GRID' : 'LIST'} title="Switch view (Ctrl+Shift+L)" onClick={() => setListView((prev) => !prev)} />
        </div>
      </div>

      <div className="flex-1 overflow-auto scrollbar-thin p-[1vh]">
        {problem ? (
          <div className="h-full flex flex-col items-center justify-center gap-[1.2vh] text-center px-[3vh]">
            <div className="w-[4.5vh] h-[4.5vh] text-muthur-accent"><FileIcon type="lock" /></div>
            <div className="text-[max(10.5px,1.3vh)] text-muthur-secondary leading-relaxed max-w-[60vh]">{problem}</div>
            <HeaderButton label="BACK HOME" onClick={() => void load(home)} />
          </div>
        ) : (
          <div
            className={listView ? 'flex flex-col' : 'grid gap-[1vh]'}
            style={listView ? undefined : { gridTemplateColumns: 'repeat(auto-fill, minmax(9vh, 1fr))', gridAutoRows: '8.4vh' }}
          >
            {items.map((entry, index) => {
              const parent = entry === PARENT;
              return (
                <button
                  type="button"
                  key={entry.path}
                  title={parent ? 'Parent folder' : entry.name}
                  onClick={() => (parent ? goUp() : openEntry(entry))}
                  className={`file-entry ${listView ? 'file-entry-row' : 'file-entry-tile'} ${entry.is_dir && !parent ? 'text-muthur-secondary' : 'text-muthur-primary'}`}
                  // Tiles arrive one after another, but a big folder must not
                  // take seconds to appear.
                  style={{ animationDelay: `${Math.min(index, 24) * 15}ms` }}
                >
                  <span className="file-entry-icon"><FileIcon type={parent ? 'up' : getIconType(entry)} /></span>
                  <span className="truncate min-w-0 max-w-full">{entry.name}</span>
                  {listView && !parent && (
                    <span className="ml-auto opacity-60 tabular-nums shrink-0">{entry.is_dir ? 'DIR' : formatBytes(entry.size)}</span>
                  )}
                </button>
              );
            })}
            {!entries.length && <div className="self-center text-[max(10.5px,1.2vh)] text-muthur-secondary opacity-50 px-[1vh]">EMPTY FOLDER</div>}
          </div>
        )}
      </div>

      {disk && (
        <div className="shrink-0 px-[1vh] py-[0.4vh] border-t border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.15)] flex items-center gap-[1vh] text-[max(10.5px,1.1vh)]">
          <span className="text-muthur-secondary opacity-60 shrink-0">{disk.mount_point}</span>
          <div className="flex-1 h-[0.6vh] bg-[rgba(var(--color-r),var(--color-g),var(--color-b),0.08)] overflow-hidden">
            <div className={`h-full status-fill-${statusLevel(disk.used_percent, 80, 95)}`} style={{ width: `${disk.used_percent}%` }} />
          </div>
          <span className={`tabular-nums shrink-0 status-${statusLevel(disk.used_percent, 80, 95)}`}>{disk.used_percent.toFixed(0)}%</span>
        </div>
      )}
    </div>
  );
}

const PARENT: FileEntry = { name: '..', path: '..', is_dir: true, size: 0, modified: 0 };

function HeaderButton({ label, active, title, onClick }: { label: string; active?: boolean; title?: string; onClick: () => void }) {
  return (
    <button
      type="button"
      title={title}
      aria-pressed={active}
      onClick={onClick}
      className={`text-[max(10.5px,1.1vh)] border px-[0.7vh] py-[0.2vh] transition-colors ${
        active
          ? 'border-muthur-primary text-muthur-primary'
          : 'border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.2)] text-muthur-secondary opacity-75 hover:opacity-100'
      }`}
    >
      {label}
    </button>
  );
}
