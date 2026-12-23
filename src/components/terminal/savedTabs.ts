import { parseSavedTabs, type OpenTabs, type SavedTabs } from '../../core/openTabs';

const STORAGE_KEY = 'muthur-open-tabs';

/**
 * Pause before a change is stored. At shutdown the system ends the shells and
 * MUTHUR together; without the pause the closing shells would be saved as
 * closed tabs just before MUTHUR ends too.
 */
const SAVE_DELAY_MS = 1000;

/** A start that lasts this long counts as working. */
const STABLE_AFTER_MS = 5000;

/** Keeps the stored tabs in step with the open ones. */
export function createTabStore(describe: () => OpenTabs) {
  let starts = 0;
  let ready = false;
  let enabled = true;
  let saveTimer: number | undefined;
  let stableTimer: number | undefined;

  const write = (tabs: OpenTabs) => {
    try {
      window.localStorage.setItem(STORAGE_KEY, JSON.stringify({ ...tabs, starts } satisfies SavedTabs));
    } catch (error) {
      // A full disk must not keep the shell from opening.
      console.error('Open tabs could not be stored:', error);
    }
  };

  return {
    /** Reads the tabs of the last run and notes that a start is under way. */
    begin(): SavedTabs | null {
      const saved = parseSavedTabs(window.localStorage.getItem(STORAGE_KEY));
      if (saved) {
        starts = saved.starts + 1;
        write({ tabs: saved.tabs, active: saved.active });
      }
      return saved;
    },
    /** Every tab is open: changes count from now on. */
    ready() {
      ready = true;
      this.changed();
      stableTimer = window.setTimeout(() => {
        starts = 0;
        this.changed();
      }, STABLE_AFTER_MS);
    },
    changed() {
      if (!ready || !enabled) return;
      window.clearTimeout(saveTimer);
      saveTimer = window.setTimeout(() => write(describe()), SAVE_DELAY_MS);
    },
    /** Turning it off also deletes what was stored. */
    setEnabled(value: boolean) {
      enabled = value;
      if (enabled) {
        this.changed();
        return;
      }
      window.clearTimeout(saveTimer);
      window.localStorage.removeItem(STORAGE_KEY);
    },
    stop() {
      ready = false;
      window.clearTimeout(saveTimer);
      window.clearTimeout(stableTimer);
    },
  };
}
