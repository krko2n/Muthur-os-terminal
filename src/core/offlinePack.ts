// The command that installs the optional offline pack.
// No React, no Tauri: covered by unit tests.

export interface OfflinePackChoice {
  ai: boolean;
  wiki: boolean;
  maps: boolean;
  docs: boolean;
  aiModel: string;
  wikiUrl: string;
  mapUrl: string;
}

export function shellQuote(value: string): string {
  return `'${value.replace(/'/g, `'\\''`)}'`;
}

/** File name without its extension, to store a download under. */
function nameOf(url: string, extension: string): string {
  const file = url.split(/[?#]/)[0].split('/').pop() ?? '';
  return file.endsWith(extension) ? file.slice(0, -extension.length) : file;
}

export function offlinePackCommand(choice: OfflinePackChoice, action: '--install' | '--update'): string {
  const flag = (on: boolean) => (on ? '1' : '0');
  const env = [
    `MUTHUR_OFFLINE_AI=${flag(choice.ai)}`,
    `MUTHUR_OFFLINE_WIKI=${flag(choice.wiki)}`,
    `MUTHUR_OFFLINE_MAPS=${flag(choice.maps)}`,
    `MUTHUR_OFFLINE_DOCS=${flag(choice.docs)}`,
  ];
  if (choice.ai) env.push(`MUTHUR_AI_MODEL=${shellQuote(choice.aiModel)}`);
  const wikiUrl = choice.wikiUrl.trim();
  if (choice.wiki && wikiUrl) {
    env.push(`MUTHUR_WIKI_PACK=${shellQuote(nameOf(wikiUrl, '.zim'))}`, `MUTHUR_WIKI_ZIM_URL=${shellQuote(wikiUrl)}`);
  }
  const mapUrl = choice.mapUrl.trim();
  if (choice.maps && mapUrl) {
    env.push(`MUTHUR_MAP_REGION=${shellQuote(nameOf(mapUrl, '.mbtiles'))}`, `MUTHUR_MAPS_URL=${shellQuote(mapUrl)}`);
  }
  return [...env, 'muthur-offline-pack', action].join(' ');
}
