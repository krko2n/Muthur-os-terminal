// Which tabs come back after a restart. No React, no storage: unit tested.
//
// Only shells (as a new shell in the same folder) and web tabs (as their
// address) are kept. Programs are never started again, and neither output nor
// typed commands are stored.

export type SavedTab =
  | { type: 'shell'; folder: string }
  | { type: 'web'; address: string };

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

/** After this many failed starts in a row the saved tabs may be the cause. */
export const MAX_FAILED_STARTS = 2;

function readTab(value: unknown): SavedTab | null {
  const tab = value as { type?: unknown; folder?: unknown; address?: unknown } | null;
  if (tab?.type === 'shell') {
    const folder = typeof tab.folder === 'string' && tab.folder.startsWith('/') ? tab.folder : '';
    return { type: 'shell', folder };
  }
  if (tab?.type === 'web' && typeof tab.address === 'string' && /^(https?|muthur):\/\//.test(tab.address)) {
    return { type: 'web', address: tab.address };
  }
  return null;
}

export function parseSavedTabs(raw: string | null): SavedTabs | null {
  try {
    const data = JSON.parse(raw ?? 'null');
    if (!Array.isArray(data?.tabs)) return null;
    const read = (data.tabs as unknown[]).slice(0, MAX_SAVED_TABS).map(readTab);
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
    active = tabs.findIndex((tab) => tab.type === 'shell' && tab.folder === launchFolder);
    if (active < 0) active = tabs.push({ type: 'shell', folder: launchFolder }) - 1;
  }
  return { tabs, active };
}
