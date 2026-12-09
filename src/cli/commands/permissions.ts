import { KNOWN_PERMISSIONS, renderPermissions } from '../../security/permissions';
import { detectCommandRisks } from '../../commandSafety';

const USAGE = [
  'muthur permissions',
  '',
  'Usage:',
  '  muthur permissions list               permissions a package may request',
  '  muthur permissions check "<command>"  show why a shell command needs confirmation',
].join('\n');

export function runPermissionsCommand(args: readonly string[] = []): number {
  const [sub, ...rest] = args;
  if (!sub || sub === '--help' || sub === '-h') {
    console.log(USAGE);
    return 0;
  }
  if (sub === 'list') {
    console.log(renderPermissions([...KNOWN_PERMISSIONS]));
    return 0;
  }
  if (sub === 'check') {
    const command = rest.join(' ').trim();
    if (!command) {
      console.error('Usage: muthur permissions check "<command>"');
      return 1;
    }
    const risks = detectCommandRisks(command);
    if (!risks.length) {
      console.log(`No risks found: ${command}`);
      return 0;
    }
    console.log(`Needs confirmation: ${command}`);
    for (const risk of risks) console.log(`  - ${risk}`);
    return 2;
  }
  console.error(`Unknown permissions command: ${sub}`);
  console.error('Run `muthur permissions --help` for available permissions commands.');
  return 1;
}
