// Which tabs come back after a restart. No React, no storage: unit tested.
//
// Only shells (as a new shell in the same folder) and web tabs (as their
// address) are kept. Programs are never started again, and neither output nor
// typed commands are stored.

import { MAX_PANES, clampRatio, leaves, type Pane } from './panes';

export interface SavedShellTab {
  type: 'shell';
  /** Folder of the shell that had the keyboard. */
  folder: string;
  /** The layout of a split tab, with folders in place of shells. */
  panes?: Pane;
  /** Position of the shell that had the keyboard among the panes. */
  activePane?: number;
}

export type SavedTab = SavedShellTab | { type: 'web'; address: string };

export interface OpenTabs {
  tabs: SavedTab[];
  /** Position of the tab on screen. */
  active: number;
}

export interface SavedTabs extends OpenTabs {
  /** Starts that did not get far enough to count as working. */
  starts: number;
}

/** Every shell is a process, so a damaged file must not start hundreds. */
export const MAX_SAVED_TABS = 20;
export const MAX_SAVED_SHELLS = 32;

/** After this many failed starts in a row the saved tabs may be the cause. */
export const MAX_FAILED_STARTS = 2;

const readFolder = (value: unknown) => (typeof value === 'string' && value.startsWith('/') ? value : '');

function readPanes(value: unknown): Pane {
  const split = value as { direction?: unknown; ratio?: unknown; first?: unknown; second?: unknown } | null;
  if (split?.direction !== 'row' && split?.direction !== 'column') return readFolder(value);
  return {
    direction: split.direction,
    ratio: clampRatio(Number(split.ratio)),
    first: readPanes(split.first),
    second: readPanes(split.second),
  };
}

function readTab(value: unknown): SavedTab | null {
  const tab = value as { type?: unknown; folder?: unknown; panes?: unknown; activePane?: unknown; address?: unknown } | null;
  if (tab?.type === 'shell') {
    const folder = readFolder(tab.folder);
    const panes = readPanes(tab.panes);
    const count = leaves(panes).length;
    if (count < 2 || count > MAX_PANES) return { type: 'shell', folder };
    const activePane = Number.isInteger(tab.activePane) ? Math.min(count - 1, Math.max(0, Number(tab.activePane))) : 0;
    return { type: 'shell', folder, panes, activePane };
  }
  if (tab?.type === 'web' && typeof tab.address === 'string' && /^(https?|muthur):\/\//.test(tab.address)) {
    return { type: 'web', address: tab.address };
  }
  return null;
}

export function foldersOf(tab: SavedShellTab): string[] {
  return tab.panes === undefined ? [tab.folder] : leaves(tab.panes);
}

export function parseSavedTabs(raw: string | null): SavedTabs | null {
  try {
    const data = JSON.parse(raw ?? 'null');
    if (!Array.isArray(data?.tabs)) return null;
    let shells = 0;
    const read = (data.tabs as unknown[]).slice(0, MAX_SAVED_TABS).map(readTab).map((tab) => {
      if (tab?.type === 'shell') shells += foldersOf(tab).length;
      return shells > MAX_SAVED_SHELLS ? null : tab;
    });
    const tabs = read.filter((tab) => tab !== null);
    const active = tabs.indexOf(read[data.active] as SavedTab);
    return { tabs, active: Math.max(0, active), starts: Number.isInteger(data.starts) ? data.starts : 0 };
  } catch {
    return null;
  }
}

/**
 * The tabs to open at startup. There is always a shell. `launchFolder` is set
 * when MUTHUR was started from a certain folder (`cd project && muthur`): that
 * folder then gets the active shell, as it would without saved tabs.
 */
export function tabsToOpen(saved: SavedTabs | null, launchFolder = ''): OpenTabs {
  const usable = saved && saved.starts < MAX_FAILED_STARTS ? saved : null;
  const tabs = [...(usable?.tabs ?? [])];
  let active = usable?.active ?? 0;
  if (!tabs.some((tab) => tab.type === 'shell')) {
    tabs.unshift({ type: 'shell', folder: launchFolder });
    active = tabs.length > 1 ? active + 1 : 0;
  }
  if (launchFolder) {
    active = tabs.findIndex((tab) => tab.type === 'shell' && foldersOf(tab).includes(launchFolder));
    const tab = tabs[active];
    if (tab?.type !== 'shell') active = tabs.push({ type: 'shell', folder: launchFolder }) - 1;
    else if (tab.panes) tabs[active] = { ...tab, folder: launchFolder, activePane: foldersOf(tab).indexOf(launchFolder) };
  }
  return { tabs, active };
}
