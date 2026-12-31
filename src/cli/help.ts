export interface CliCommand {
  readonly usage: string;
  readonly summary: string;
}

export const CLI_COMMANDS: readonly CliCommand[] = [
  { usage: 'status', summary: 'host, memory, uptime and terminal-only readiness' },
  { usage: 'doctor', summary: 'check this machine for everything MUTHUR needs' },
  { usage: 'config show', summary: 'print the resolved configuration' },
  { usage: 'config validate', summary: 'check config.toml for errors and unknown keys' },
  { usage: 'package list', summary: 'list installed content packs' },
  { usage: 'package inspect <dir>', summary: 'show a package and any problems' },
  { usage: 'package validate <dir>', summary: 'exit 0 when a package is valid' },
  { usage: 'permissions list', summary: 'permissions a package may request' },
  { usage: 'permissions check "<cmd>"', summary: 'show why a shell command needs confirmation' },
  { usage: 'wiki search <words>', summary: 'search the offline archive' },
  { usage: 'wiki open <title>', summary: 'print one archive entry' },
];

export const PLANNED_COMMANDS: readonly string[] = ['shell', 'exec'];

export function renderHelp(version: string): string {
  const width = Math.max(...CLI_COMMANDS.map((c) => c.usage.length));
  return [
    `muthur ${version}`,
    '',
    'Usage:',
    '  muthur                 open the MUTHUR desktop, or show this help without one',
    '  muthur <command>       run a terminal-only command',
    '  muthur --version',
    '',
    'Commands:',
    ...CLI_COMMANDS.map((c) => `  ${c.usage.padEnd(width)}  ${c.summary}`),
    '',
    'Aliases: info, sysinfo -> status; conf, settings -> config show;',
    '         perms -> permissions list; pkg -> package; check -> doctor',
    '',
    `Planned: ${PLANNED_COMMANDS.join(', ')}`,
    '',
    'GUI, AI, cloud, and network access are optional. Every command works offline.',
  ].join('\n');
}

export function renderVersion(version: string): string {
  return `muthur ${version}`;
}
