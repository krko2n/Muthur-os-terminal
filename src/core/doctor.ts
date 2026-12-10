import * as fs from 'node:fs';
import * as os from 'node:os';
import { readMuthurConfig } from './config';
import { findOnPath, packDirs, packRoots } from './paths';
import { formatBytes } from './metrics';

export type CheckStatus = 'ok' | 'warn' | 'fail';

export interface DoctorCheck {
  readonly name: string;
  readonly status: CheckStatus;
  readonly detail: string;
  /** Required checks decide whether terminal-only mode is ready; the rest are advisory. */
  readonly required: boolean;
}

/** Everything the doctor reads from the machine, so tests can supply a fake one. */
export interface DoctorProbe {
  readonly env: Record<string, string | undefined>;
  readonly nodeVersion: string;
  which(command: string): string | null;
  isExecutable(path: string): boolean;
  freeBytes(path: string): number | null;
  configStatus(): { ok: boolean; exists: boolean; path: string; error?: string };
  packCount(): number;
  home: string;
}

const MIN_NODE_MAJOR = 18;
const LOW_DISK_BYTES = 2 * 1024 ** 3;
const EDITORS = ['nano', 'micro', 'vim', 'vi'];

export function systemProbe(): DoctorProbe {
  return {
    env: process.env,
    nodeVersion: process.version,
    home: os.homedir(),
    which: (command) => findOnPath(command),
    isExecutable: (p) => {
      try {
        fs.accessSync(p, fs.constants.X_OK);
        return true;
      } catch {
        return false;
      }
    },
    freeBytes: (p) => {
      try {
        const s = fs.statfsSync(p);
        return s.bavail * s.bsize;
      } catch {
        return null;
      }
    },
    configStatus: () => {
      const r = readMuthurConfig();
      return r.ok ? { ok: true, exists: r.exists, path: r.path } : { ok: false, exists: true, path: r.path, error: r.error };
    },
    packCount: () => packDirs(packRoots()).length,
  };
}

export function runDoctorChecks(probe: DoctorProbe = systemProbe()): DoctorCheck[] {
  const checks: DoctorCheck[] = [];
  const add = (name: string, status: CheckStatus, detail: string, required: boolean) =>
    checks.push({ name, status, detail, required });

  const major = Number(probe.nodeVersion.replace(/^v/, '').split('.')[0]);
  add('node', major >= MIN_NODE_MAJOR ? 'ok' : 'fail',
    major >= MIN_NODE_MAJOR ? probe.nodeVersion : `${probe.nodeVersion} is too old; need ${MIN_NODE_MAJOR} or newer`, true);

  const shell = probe.env.SHELL || probe.which('bash') || probe.which('sh');
  if (shell && probe.isExecutable(shell)) add('shell', 'ok', shell, true);
  else add('shell', 'fail', shell ? `${shell} is not executable` : 'no SHELL set and no bash/sh on PATH', true);

  const config = probe.configStatus();
  if (!config.ok) add('config', 'fail', config.error ?? `cannot read ${config.path}`, true);
  else add('config', 'ok', config.exists ? config.path : `${config.path} not found, using defaults`, true);

  const editor = probe.env.EDITOR || EDITORS.find((e) => probe.which(e)) || null;
  add('editor', editor ? 'ok' : 'warn', editor ?? `none of ${EDITORS.join(', ')} found; files open read-only`, false);

  const free = probe.freeBytes(probe.home);
  if (free === null) add('disk', 'warn', `cannot read free space for ${probe.home}`, false);
  else add('disk', free < LOW_DISK_BYTES ? 'warn' : 'ok', `${formatBytes(free)} free in ${probe.home}`, false);

  const packs = probe.packCount();
  add('packs', packs > 0 ? 'ok' : 'warn', packs > 0 ? `${packs} content pack(s) installed` : 'no content packs installed (wiki search is empty)', false);

  const gui = probe.which('muthur-os-terminal') || probe.which('muthur-bin');
  add('gui', gui ? 'ok' : 'warn', gui ?? 'desktop app not installed (optional; terminal-only mode still works)', false);

  const ollama = probe.which('ollama');
  add('ai', ollama ? 'ok' : 'warn', ollama ? `${ollama} (not contacted; AI stays optional)` : 'ollama not installed (optional)', false);

  return checks;
}

/** Terminal-only mode is ready when no required check failed. */
export function terminalOnlyReady(checks: readonly DoctorCheck[]): boolean {
  return checks.every((c) => !(c.required && c.status === 'fail'));
}

export function renderDoctor(checks: readonly DoctorCheck[]): string {
  const label: Record<CheckStatus, string> = { ok: '[ OK ]', warn: '[WARN]', fail: '[FAIL]' };
  const width = Math.max(...checks.map((c) => c.name.length));
  const lines = checks.map((c) => `${label[c.status]} ${c.name.padEnd(width)}  ${c.detail}`);
  const fails = checks.filter((c) => c.status === 'fail').length;
  const warns = checks.filter((c) => c.status === 'warn').length;
  return [
    'Muthur doctor',
    '',
    ...lines,
    '',
    `Terminal-only ready: ${terminalOnlyReady(checks) ? 'yes' : 'no'} (${fails} failed, ${warns} warnings)`,
  ].join('\n');
}
