import * as fs from 'node:fs';
import * as os from 'node:os';
import * as path from 'node:path';

export interface MuthurAiConfig {
  readonly model: string;
  readonly baseUrl: string;
}

export interface MuthurConfig {
  readonly ai: MuthurAiConfig;
}

export interface MuthurConfigLoadOk {
  readonly ok: true;
  readonly path: string;
  readonly exists: boolean;
  readonly config: MuthurConfig;
  readonly sources: readonly string[];
}

export interface MuthurConfigLoadError {
  readonly ok: false;
  readonly path: string;
  readonly error: string;
}

export type MuthurConfigLoadResult = MuthurConfigLoadOk | MuthurConfigLoadError;

const DEFAULT_CONFIG: MuthurConfig = {
  ai: {
    model: 'llama3.2',
    baseUrl: 'http://localhost:11434',
  },
};

function configHome(): string {
  const xdgConfigHome = process.env.XDG_CONFIG_HOME;
  if (xdgConfigHome) return xdgConfigHome;
  return path.join(os.homedir(), '.config');
}

export function resolveMuthurConfigPath(): string {
  const explicitPath = process.env.MUTHUR_CONFIG;
  if (explicitPath) return explicitPath;
  // Same file the GUI backend reads (crates/muthur-core/src/ai.rs) and the installer creates.
  return path.join(configHome(), 'muthur', 'config.toml');
}

type TomlTable = Record<string, Record<string, string | number | boolean>>;

/**
 * Parses the TOML subset MUTHUR config uses: [section] headers, comments, and
 * key = "string" | number | true/false. Throws with a line number otherwise.
 */
export function parseConfigToml(source: string): TomlTable {
  const tables: TomlTable = { '': {} };
  let current = '';
  source.split(/\r?\n/).forEach((rawLine, index) => {
    const line = rawLine.replace(/\s+#.*$/, '').trim();
    if (!line || line.startsWith('#')) return;

    const section = line.match(/^\[([A-Za-z0-9_.-]+)\]$/);
    if (section) {
      current = section[1];
      tables[current] = tables[current] ?? {};
      return;
    }

    const pair = line.match(/^([A-Za-z0-9_-]+)\s*=\s*(.+)$/);
    if (!pair) throw new Error(`line ${index + 1}: expected 'key = value' or '[section]'`);
    const [, key, rawValue] = pair;
    const quoted = rawValue.match(/^"((?:[^"\\]|\\.)*)"$/) ?? rawValue.match(/^'([^']*)'$/);
    let value: string | number | boolean;
    if (quoted) value = quoted[1].replace(/\\(["\\])/g, '$1');
    else if (rawValue === 'true' || rawValue === 'false') value = rawValue === 'true';
    else if (/^-?\d+(\.\d+)?$/.test(rawValue)) value = Number(rawValue);
    else throw new Error(`line ${index + 1}: unsupported value for '${key}'`);
    tables[current][key] = value;
  });
  return tables;
}

function isObject(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function readString(source: Record<string, unknown>, key: string, fallback: string): string {
  const value = source[key];
  return typeof value === 'string' && value.trim() ? value : fallback;
}

function mergeConfig(raw: unknown): MuthurConfig {
  if (!isObject(raw)) return DEFAULT_CONFIG;

  const ai = isObject(raw.ai) ? raw.ai : {};
  return {
    ai: {
      model: readString(ai, 'model', DEFAULT_CONFIG.ai.model),
      baseUrl: readString(ai, 'base_url', DEFAULT_CONFIG.ai.baseUrl),
    },
  };
}

function applyEnvOverrides(config: MuthurConfig): { config: MuthurConfig; sources: string[] } {
  const sources: string[] = [];
  let ai = config.ai;

  const modelOverride = process.env.MUTHUR_AI_MODEL;
  if (modelOverride) {
    ai = { ...ai, model: modelOverride };
    sources.push('MUTHUR_AI_MODEL');
  }

  const baseUrlOverride = process.env.MUTHUR_AI_BASE_URL;
  if (baseUrlOverride) {
    ai = { ...ai, baseUrl: baseUrlOverride };
    sources.push('MUTHUR_AI_BASE_URL');
  }

  return { config: { ...config, ai }, sources };
}

export function readMuthurConfig(configPath = resolveMuthurConfigPath()): MuthurConfigLoadResult {
  const sources: string[] = ['defaults'];

  if (!fs.existsSync(configPath)) {
    const withEnv = applyEnvOverrides(DEFAULT_CONFIG);
    return {
      ok: true,
      path: configPath,
      exists: false,
      config: withEnv.config,
      sources: [...sources, ...withEnv.sources],
    };
  }

  let rawConfig: unknown;
  try {
    rawConfig = parseConfigToml(fs.readFileSync(configPath, 'utf8'));
  } catch (error) {
    return {
      ok: false,
      path: configPath,
      error: `Malformed config at ${configPath}: ${error instanceof Error ? error.message : String(error)}`,
    };
  }

  const withEnv = applyEnvOverrides(mergeConfig(rawConfig));
  return {
    ok: true,
    path: configPath,
    exists: true,
    config: withEnv.config,
    sources: [...sources, 'file', ...withEnv.sources],
  };
}

export function renderMuthurConfig(result: MuthurConfigLoadResult): string {
  if (!result.ok) {
    return [`Muthur config error`, '', result.error].join('\n');
  }

  return [
    'Muthur config',
    '',
    `Path: ${result.path}`,
    `Status: ${result.exists ? 'loaded' : 'missing, using defaults'}`,
    `Sources: ${result.sources.join(', ')}`,
    '',
    'AI:',
    `  model: ${result.config.ai.model}`,
    `  baseUrl: ${result.config.ai.baseUrl}`,
  ].join('\n');
}

export interface ConfigValidation {
  readonly path: string;
  readonly exists: boolean;
  readonly errors: string[];
  readonly warnings: string[];
}

const KNOWN_KEYS: Record<string, readonly string[]> = { ai: ['model', 'base_url'] };

/** Checks the config file for syntax errors, unknown keys and bad values. A missing file is valid. */
export function validateMuthurConfig(configPath = resolveMuthurConfigPath()): ConfigValidation {
  if (!fs.existsSync(configPath)) {
    return { path: configPath, exists: false, errors: [], warnings: [] };
  }
  const errors: string[] = [];
  const warnings: string[] = [];
  let tables: TomlTable;
  try {
    tables = parseConfigToml(fs.readFileSync(configPath, 'utf8'));
  } catch (error) {
    return { path: configPath, exists: true, errors: [error instanceof Error ? error.message : String(error)], warnings };
  }

  for (const [section, values] of Object.entries(tables)) {
    const keys = Object.keys(values);
    if (section === '' && keys.length) warnings.push(`Keys outside a [section] are ignored: ${keys.join(', ')}`);
    if (section === '') continue;
    const known = KNOWN_KEYS[section];
    if (!known) {
      warnings.push(`Unknown section [${section}] is ignored`);
      continue;
    }
    for (const key of keys) {
      if (!known.includes(key)) warnings.push(`Unknown key '${section}.${key}' is ignored (known: ${known.join(', ')})`);
    }
  }

  const ai = tables.ai ?? {};
  if (ai.model !== undefined && (typeof ai.model !== 'string' || !ai.model.trim())) {
    errors.push("ai.model must be a non-empty string");
  }
  if (ai.base_url !== undefined) {
    if (typeof ai.base_url !== 'string' || !/^https?:\/\/[^\s/]+/.test(ai.base_url)) {
      errors.push(`ai.base_url must be an http(s) URL, got ${JSON.stringify(ai.base_url)}`);
    }
  }
  return { path: configPath, exists: true, errors, warnings };
}

export function renderConfigValidation(v: ConfigValidation): string {
  if (!v.exists) return `Config OK: ${v.path} not found, defaults apply.`;
  const lines = [v.errors.length ? `Config INVALID: ${v.path}` : `Config OK: ${v.path}`];
  for (const e of v.errors) lines.push(`  error: ${e}`);
  for (const w of v.warnings) lines.push(`  warning: ${w}`);
  return lines.join('\n');
}
