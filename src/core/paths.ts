import * as fs from 'node:fs';
import * as os from 'node:os';
import * as path from 'node:path';

type Env = Record<string, string | undefined>;

/**
 * Folders that may hold content packs (each pack is a folder with a
 * manifest.json). Searched in priority order; missing folders are skipped.
 * The installer and the Arch package install the bundled packs into
 * <prefix>/share/muthur/packs.
 */
export function packRoots(env: Env = process.env, home: string = os.homedir()): string[] {
  const dataHome = env.XDG_DATA_HOME || path.join(home, '.local', 'share');
  const candidates = [
    env.MUTHUR_PACKS_DIR,
    path.join(dataHome, 'muthur', 'packs'),
    '/usr/local/share/muthur/packs',
    '/usr/share/muthur/packs',
  ].filter((p): p is string => Boolean(p));

  const seen = new Set<string>();
  return candidates.filter((dir) => {
    const resolved = path.resolve(dir);
    if (seen.has(resolved) || !isDirectory(resolved)) return false;
    seen.add(resolved);
    return true;
  });
}

/** Every pack folder (one with a manifest.json) under the given roots. */
export function packDirs(roots: readonly string[]): string[] {
  return roots.flatMap((root) =>
    fs.readdirSync(root, { withFileTypes: true })
      .filter((entry) => entry.isDirectory() && fs.existsSync(path.join(root, entry.name, 'manifest.json')))
      .map((entry) => path.join(root, entry.name))
      .sort(),
  );
}

export function isDirectory(p: string): boolean {
  try {
    return fs.statSync(p).isDirectory();
  } catch {
    return false;
  }
}

/** First executable named `command` on PATH, or null. Pure filesystem scan, no shell. */
export function findOnPath(command: string, env: Env = process.env): string | null {
  for (const dir of (env.PATH || '').split(path.delimiter).filter(Boolean)) {
    const candidate = path.join(dir, command);
    try {
      fs.accessSync(candidate, fs.constants.X_OK);
      if (fs.statSync(candidate).isFile()) return candidate;
    } catch {
      // not here
    }
  }
  return null;
}
