// Address bar and link handling of the text browser.
// No React, no Tauri: covered by unit tests.

const SEARCH_URL = 'https://lite.duckduckgo.com/lite/?q=';

/** Turns what was typed in the address bar into an address: a site or a search. */
export function resolveAddress(input: string, home: string): string {
  const text = input.trim();
  if (!text) return home;
  if (/^(https?|muthur):\/\//i.test(text)) return text;
  const looksLikeHost = /^([a-z0-9-]+\.)+[a-z]{2,}(:\d+)?([/?#].*)?$/i.test(text);
  return looksLikeHost ? `https://${text}` : `${SEARCH_URL}${encodeURIComponent(text)}`;
}

export interface WebLink {
  id: number;
  url: string;
  text: string;
}

export type TextSegment = { text: string; link?: WebLink };

/**
 * Splits page text at its "[n] label" markers so the labels can be clicked.
 * Bracketed numbers that are not links (footnotes, indices) stay plain text.
 */
export function splitLinks(text: string, links: ReadonlyMap<number, WebLink>): TextSegment[] {
  const segments: TextSegment[] = [];
  const marker = /\[(\d+)\] /g;
  let plainFrom = 0;
  for (let match = marker.exec(text); match; match = marker.exec(text)) {
    const link = links.get(Number(match[1]));
    if (!link || !text.startsWith(link.text, marker.lastIndex)) continue;
    if (match.index > plainFrom) segments.push({ text: text.slice(plainFrom, match.index) });
    segments.push({ text: link.text, link });
    plainFrom = marker.lastIndex + link.text.length;
    marker.lastIndex = plainFrom;
  }
  if (plainFrom < text.length) segments.push({ text: text.slice(plainFrom) });
  return segments;
}
