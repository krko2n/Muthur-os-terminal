import { loadPackageDir, LoadedPackage } from '../../packages/loader';
import { packDirs, packRoots } from '../../core/paths';

const USAGE = [
  'muthur package',
  '',
  'Usage:',
  '  muthur package list             list installed content packs',
  '  muthur package inspect <dir>    show a package and any problems',
  '  muthur package validate <dir>   exit 0 when the package is valid',
].join('\n');

function describe(pkg: LoadedPackage): string {
  const m = pkg.manifest;
  const lines = [
    `Package: ${m ? `${m.name} (${m.id}) ${m.version}` : pkg.dir}`,
    `Folder:  ${pkg.dir}`,
  ];
  if (m) {
    lines.push(`Type:    ${m.type}`);
    if (m.description) lines.push(`About:   ${m.description}`);
    if (m.author) lines.push(`Author:  ${m.author}`);
    if (m.license) lines.push(`License: ${m.license}`);
    if (m.entrypoint) lines.push(`Entry:   ${m.entrypoint}`);
    if (m.dependencies?.length) lines.push(`Needs:   ${m.dependencies.join(', ')}`);
  }
  lines.push(`Files:   ${pkg.fileCount}`);
  lines.push(`Permissions: ${pkg.permissions.length ? pkg.permissions.join(', ') : 'none'}`);
  for (const e of pkg.errors) lines.push(`  error: ${e}`);
  for (const w of pkg.warnings) lines.push(`  warning: ${w}`);
  lines.push(`Status:  ${pkg.ok ? 'valid' : 'INVALID'}`);
  return lines.join('\n');
}

export function runPackageCommand(args: readonly string[] = []): number {
  const [sub, target] = args;
  if (!sub || sub === '--help' || sub === '-h') {
    console.log(USAGE);
    return 0;
  }

  if (sub === 'list') {
    const roots = packRoots();
    const dirs = packDirs(roots);
    if (!dirs.length) {
      console.log(`No content packs installed.${roots.length ? '' : ' Searched: MUTHUR_PACKS_DIR, ~/.local/share/muthur/packs, /usr/local/share/muthur/packs, /usr/share/muthur/packs'}`);
      return 0;
    }
    for (const dir of dirs) {
      const pkg = loadPackageDir(dir);
      const m = pkg.manifest;
      console.log(`${pkg.ok ? ' ' : '!'} ${(m?.id ?? dir).padEnd(24)} ${(m?.type ?? '?').padEnd(8)} ${m?.version ?? ''}  ${dir}`);
    }
    return 0;
  }

  if (sub === 'inspect' || sub === 'validate') {
    if (!target) {
      console.error(`Usage: muthur package ${sub} <dir>`);
      return 1;
    }
    const pkg = loadPackageDir(target);
    if (sub === 'inspect') console.log(describe(pkg));
    else if (pkg.ok) console.log(`Package OK: ${pkg.manifest?.id} ${pkg.manifest?.version}`);
    else {
      console.error(`Package INVALID: ${target}`);
      for (const e of pkg.errors) console.error(`  error: ${e}`);
    }
    return pkg.ok ? 0 : 1;
  }

  console.error(`Unknown package command: ${sub}`);
  console.error('Run `muthur package --help` for available package commands.');
  return 1;
}
