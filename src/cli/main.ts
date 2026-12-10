import { runConfigCommand } from './commands/config';
import { runDoctorCommand } from './commands/doctor';
import { runPackageCommand } from './commands/package';
import { runPermissionsCommand } from './commands/permissions';
import { runStatusCommand } from './commands/status';
import { runWikiCommand } from './commands/wiki';
import { resolveAlias } from './aliases';
import { renderHelp, renderVersion } from './help';
import { version } from '../../package.json';

// Single source of truth for the version: package.json (bundled at build time).
const CLI_VERSION = version;

const COMMANDS: Record<string, (args: readonly string[]) => number> = {
  status: () => runStatusCommand(),
  doctor: () => runDoctorCommand(),
  config: runConfigCommand,
  package: runPackageCommand,
  permissions: runPermissionsCommand,
  wiki: runWikiCommand,
};

export function runCli(rawArgs: readonly string[] = []): number {
  const [command, ...rest] = resolveAlias(rawArgs);

  if (!command || command === '--help' || command === '-h' || command === 'help') {
    console.log(renderHelp(CLI_VERSION));
    return 0;
  }

  if (command === '--version' || command === '-v' || command === 'version') {
    console.log(renderVersion(CLI_VERSION));
    return 0;
  }

  const handler = COMMANDS[command];
  if (handler) return handler(rest);

  console.error(`Unknown command: ${command}`);
  console.error('Run `muthur --help` for available commands.');
  return 1;
}

process.exitCode = runCli(process.argv.slice(2));
