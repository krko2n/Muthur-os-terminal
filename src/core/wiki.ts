import * as fs from 'node:fs';
import * as path from 'node:path';

export interface WikiEntry {
  readonly title: string;
  readonly category: string;
  readonly source: string;
  readonly text: string;
  readonly pack: string;
}

export interface WikiHit {
  readonly entry: WikiEntry;
  readonly score: number;
  readonly snippet: string;
}

function jsonlFiles(dir: string): string[] {
  return fs.readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) return jsonlFiles(full);
    return entry.name.endsWith('.jsonl') ? [full] : [];
  });
}

/** Loads every wiki entry (JSONL lines with title/category/source/text) from the given pack folders. */
export function loadWikiEntries(packDirs: readonly string[]): WikiEntry[] {
  const entries: WikiEntry[] = [];
  for (const dir of packDirs) {
    const pack = path.basename(dir);
    for (const file of jsonlFiles(dir)) {
      for (const line of fs.readFileSync(file, 'utf8').split(/\r?\n/)) {
        if (!line.trim()) continue;
        try {
          const row = JSON.parse(line) as Record<string, unknown>;
          if (typeof row.title === 'string' && typeof row.text === 'string') {
            entries.push({
              title: row.title,
              text: row.text,
              category: typeof row.category === 'string' ? row.category : 'general',
              source: typeof row.source === 'string' ? row.source : pack,
              pack,
            });
          }
        } catch {
          // A broken line never hides the rest of the archive.
        }
      }
    }
  }
  return entries;
}

function snippetAround(text: string, term: string, radius = 60): string {
  const at = text.toLowerCase().indexOf(term);
  if (at < 0) return text.length > radius * 2 ? `${text.slice(0, radius * 2).trimEnd()}...` : text;
  const start = Math.max(0, at - radius);
  const end = Math.min(text.length, at + term.length + radius);
  return `${start > 0 ? '...' : ''}${text.slice(start, end).trim()}${end < text.length ? '...' : ''}`;
}

/**
 * Case-insensitive search. Every word of the query must appear somewhere in
 * the entry; title matches rank above category matches, which rank above text.
 */
export function searchWiki(entries: readonly WikiEntry[], query: string, limit = 10): WikiHit[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return [];

  const hits: WikiHit[] = [];
  for (const entry of entries) {
    const title = entry.title.toLowerCase();
    const category = entry.category.toLowerCase();
    const text = entry.text.toLowerCase();
    let score = 0;
    let all = true;
    for (const word of words) {
      const s = (title.includes(word) ? 10 : 0) + (category.includes(word) ? 4 : 0) + (text.includes(word) ? 1 : 0);
      if (s === 0) {
        all = false;
        break;
      }
      score += s;
    }
    if (all) hits.push({ entry, score, snippet: snippetAround(entry.text, words[0]) });
  }
  return hits.sort((a, b) => b.score - a.score || a.entry.title.localeCompare(b.entry.title)).slice(0, limit);
}

/** Exact (case-insensitive) title lookup, falling back to the best search hit. */
export function findWikiEntry(entries: readonly WikiEntry[], title: string): WikiEntry | null {
  const wanted = title.trim().toLowerCase();
  return entries.find((e) => e.title.toLowerCase() === wanted) ?? searchWiki(entries, title, 1)[0]?.entry ?? null;
}
