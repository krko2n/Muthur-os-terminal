import { readMuthurConfig, renderConfigValidation, renderMuthurConfig, validateMuthurConfig } from '../../core/config';

const USAGE = [
  'muthur config',
  '',
  'Usage:',
  '  muthur config show       print the resolved local configuration',
  '  muthur config validate   check config.toml for errors and unknown keys',
].join('\n');

export function runConfigCommand(args: readonly string[] = []): number {
  const [subcommand] = args;

  if (!subcommand || subcommand === '--help' || subcommand === '-h') {
    console.log(USAGE);
    return 0;
  }

  if (subcommand === 'show') {
    const result = readMuthurConfig();
    console.log(renderMuthurConfig(result));
    return result.ok ? 0 : 1;
  }

  if (subcommand === 'validate') {
    const validation = validateMuthurConfig();
    const text = renderConfigValidation(validation);
    if (validation.errors.length) console.error(text);
    else console.log(text);
    return validation.errors.length ? 1 : 0;
  }

  console.error(`Unknown config command: ${subcommand}`);
  console.error('Run `muthur config --help` for available config commands.');
  return 1;
}
