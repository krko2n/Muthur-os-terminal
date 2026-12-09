// Older and more intuitive names accepted for canonical commands
// (docs/OLD_MUTHUR_COMPATIBILITY_REPORT.md, phase 2: accepted silently).
const ALIASES: Record<string, readonly string[]> = {
  info: ['status'],
  sysinfo: ['status'],
  conf: ['config', 'show'],
  settings: ['config', 'show'],
  perms: ['permissions', 'list'],
  pkg: ['package'],
  check: ['doctor'],
};

/** Rewrites an aliased command line to its canonical form; other input is returned unchanged. */
export function resolveAlias(args: readonly string[]): readonly string[] {
  const [first, ...rest] = args;
  const target = first ? ALIASES[first] : undefined;
  if (!target) return args;
  // 'muthur pkg' alone lists packs; 'muthur pkg inspect x' keeps its subcommand.
  if (first === 'pkg' && rest.length === 0) return ['package', 'list'];
  return [...target, ...rest];
}

export const ALIAS_NAMES = Object.keys(ALIASES);
