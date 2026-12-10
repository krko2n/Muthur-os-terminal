import { findWikiEntry, loadWikiEntries, searchWiki } from '../../core/wiki';
import { packDirs, packRoots } from '../../core/paths';

const USAGE = [
  'muthur wiki',
  '',
  'Usage:',
  '  muthur wiki search <words>   search the offline archive',
  '  muthur wiki open <title>     print one entry in full',
  '  muthur wiki <words>          same as search',
].join('\n');

export function runWikiCommand(args: readonly string[] = []): number {
  const [sub, ...rest] = args;
  if (!sub || sub === '--help' || sub === '-h') {
    console.log(USAGE);
    return 0;
  }

  const entries = loadWikiEntries(packDirs(packRoots()));
  if (!entries.length) {
    console.error('The offline archive is empty: no content packs with wiki data are installed.');
    console.error('Install packs with the MUTHUR installer, or point MUTHUR_PACKS_DIR at a packs folder.');
    return 1;
  }

  if (sub === 'open') {
    const entry = findWikiEntry(entries, rest.join(' '));
    if (!entry) {
      console.error(`No entry matches: ${rest.join(' ')}`);
      return 1;
    }
    console.log([entry.title, `${entry.category} | ${entry.source} | pack ${entry.pack}`, '', entry.text].join('\n'));
    return 0;
  }

  const query = (sub === 'search' ? rest : args).join(' ');
  const hits = searchWiki(entries, query);
  if (!hits.length) {
    console.log(`No results for "${query}" in ${entries.length} entries.`);
    return 1;
  }
  for (const hit of hits) {
    console.log(`${hit.entry.title}  [${hit.entry.category}]`);
    console.log(`  ${hit.snippet}`);
  }
  console.log(`\n${hits.length} result(s). Read one with: muthur wiki open "<title>"`);
  return 0;
}
