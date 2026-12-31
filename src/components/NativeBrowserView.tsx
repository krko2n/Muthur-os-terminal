import { useEffect, useMemo, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { playSound } from '../audio';
import { SHORTCUTS } from '../core/shortcuts';
import { splitLinks, type WebLink } from '../core/webText';

interface TextBlock {
  type: string;
  level?: number;
  text?: string;
  id?: number;
  url?: string;
  alt?: string;
  items?: string[];
  code?: string;
  headers?: string[];
  rows?: string[][];
}

interface BrowserDocument {
  title: string;
  url: string;
  blocks: TextBlock[];
  links: WebLink[];
}

interface NativeBrowserViewProps {
  url: string;
  onNavigate: (url: string) => void;
}

const SEARCH_HOME = 'https://lite.duckduckgo.com/lite/';
const FALLBACK_SEARCH = 'https://lite.duckduckgo.com/lite/?q=';

const LOCAL_MANUAL: BrowserDocument = {
  title: 'MUTHUR Offline Manual',
  url: 'muthur://manual',
  links: [],
  blocks: [
    { type: 'Heading', level: 1, text: 'MUTHUR OFFLINE MANUAL' },
    { type: 'Paragraph', text: 'This page works without a network connection. For the full manual, type "wiki <topic>" in the AI panel or "muthur wiki search <topic>" in a shell.' },
    { type: 'Heading', level: 2, text: 'Keyboard' },
    { type: 'Table', headers: ['Keys', 'Action'], rows: SHORTCUTS.map(({ keys, label }) => [keys, label]) },
    { type: 'Heading', level: 2, text: 'Useful Commands' },
    { type: 'BulletList', items: ['muthur doctor - check this machine', 'muthur wiki search <topic> - search the offline archive', 'muthur-offline-pack - install the optional AI, wiki and map packs', 'muthur-ui enable / disable - start MUTHUR at login', 'kys - shut down after a ten second countdown'] },
    { type: 'Heading', level: 2, text: 'AI Panel' },
    { type: 'BulletList', items: ['# <goal> - suggest a terminal command; you run it yourself', 'wiki <topic> - search the offline archive, no AI needed', 'web <words> - search the web', 'fetch <address> - read one page as text', 'anything else - ask the local AI model (needs Ollama)'] },
    { type: 'Heading', level: 2, text: 'This Browser' },
    { type: 'Paragraph', text: 'Type an address or search words above and press Enter. Pages are shown as text, links are clickable, and pictures are drawn with characters. Pages that need JavaScript will not work here.' },
  ],
};

function getUrlHost(value: string) {
  try {
    return new URL(value).hostname.toUpperCase();
  } catch {
    return 'WEB VIEW';
  }
}

function getLoadingLabel(progress: number) {
  if (progress < 35) return 'RESOLVING WEB CHANNEL';
  if (progress < 68) return 'RENDERING DOCUMENT';
  if (progress < 95) return 'COMPOSING TEXT VIEW';
  return 'HANDOFF READY';
}

function formatError(value: string) {
  return value.replace(/^Error:\s*/i, '').replace(/^Request failed:\s*/i, '');
}

function getSearchUrl(value: string) {
  try {
    const parsed = new URL(value);
    return `${FALLBACK_SEARCH}${encodeURIComponent(parsed.hostname || value)}`;
  } catch {
    return `${FALLBACK_SEARCH}${encodeURIComponent(value || 'MUTHUR OS terminal')}`;
  }
}

export default function NativeBrowserView({ url, onNavigate }: NativeBrowserViewProps) {
  const [doc, setDoc] = useState<BrowserDocument | null>(null);
  const [loading, setLoading] = useState(false);
  const [progress, setProgress] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const contentRef = useRef<HTMLDivElement>(null);
  const requestIdRef = useRef(0);

  useEffect(() => {
    if (url.trim()) {
      fetchPage(url);
    }
  }, [url]);

  useEffect(() => {
    if (!loading) return;
    const timer = window.setInterval(() => {
      setProgress(prev => Math.min(94, prev + Math.max(2, (94 - prev) * 0.16)));
    }, 160);
    return () => window.clearInterval(timer);
  }, [loading]);

  const fetchPage = async (targetUrl: string) => {
    const target = targetUrl.trim();
    if (!target) return;

    if (target === 'muthur://manual') {
      setLoading(false);
      setProgress(100);
      setError(null);
      setDoc(LOCAL_MANUAL);
      playSound('granted', 0.07);
      return;
    }

    requestIdRef.current += 1;
    const requestId = requestIdRef.current;
    setLoading(true);
    setProgress(8);
    setError(null);

    try {
      const result = await invoke('fetch_url_structured', { url: target }) as BrowserDocument;
      if (requestIdRef.current !== requestId) return;
      setDoc(result);
      setProgress(100);
      playSound('granted', 0.07);
      if (contentRef.current) contentRef.current.scrollTop = 0;
    } catch (e) {
      if (requestIdRef.current !== requestId) return;
      setError(String(e));
      setDoc(null);
      playSound('error', 0.08);
    } finally {
      if (requestIdRef.current === requestId) {
        window.setTimeout(() => setLoading(false), 120);
      }
    }
  };

  const links = useMemo(() => new Map((doc?.links ?? []).map((link) => [link.id, link])), [doc]);

  if (loading) {
    return (
      <div className="flex-1 flex items-center justify-center p-6 font-mono">
        <div className="w-full max-w-[520px]">
          <div className="flex items-center justify-between text-[10px] tracking-widest text-muthur-secondary opacity-55 mb-2">
            <span>{getUrlHost(url)}</span>
            <span className="tabular-nums">{Math.round(progress)}%</span>
          </div>
          <div className="h-[3px] bg-[rgba(var(--color-r),var(--color-g),var(--color-b),0.08)] overflow-hidden">
            <div
              className="h-full bg-muthur-primary transition-all duration-150"
              style={{ width: `${progress}%` }}
            />
          </div>
          <div className="mt-4 text-muthur-primary text-sm tracking-[0.22em] animate-pulse">
            {getLoadingLabel(progress)}
          </div>
          <div className="mt-2 text-[11px] text-muthur-secondary opacity-45 truncate">
            {url}
          </div>
        </div>
      </div>
    );
  }

  if (error) {
    return (
      <div className="flex-1 p-5 font-mono flex items-center justify-center">
        <div className="w-full max-w-[640px] border border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.16)] bg-[rgba(var(--color-r),var(--color-g),var(--color-b),0.025)] p-4">
          <div className="flex items-center justify-between gap-3 mb-2">
            <div className="text-muthur-accent text-sm tracking-[0.18em]">WEB REQUEST FAILED</div>
            <div className="text-[11px] text-muthur-secondary opacity-45">{getUrlHost(url)}</div>
          </div>
          <div className="text-muthur-secondary opacity-78 text-sm leading-relaxed wrap-break-word">
            {formatError(error)}
          </div>
          <div className="mt-3 text-xs text-muthur-secondary opacity-55 leading-relaxed">
            The internal text browser could not fetch this page. You can retry, open the local manual, or search the target in the web tab.
          </div>
          <div className="flex flex-wrap gap-2 mt-4">
            <button
              onClick={() => fetchPage(url)}
              className="px-3 py-1.5 text-xs tracking-widest border border-muthur-primary text-muthur-primary hover:bg-[rgba(var(--color-r),var(--color-g),var(--color-b),0.08)] transition-colors"
            >
              RETRY
            </button>
            <button
              onClick={() => onNavigate(SEARCH_HOME)}
              className="px-3 py-1.5 text-xs tracking-widest border border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.22)] text-muthur-secondary hover:border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.45)] transition-colors"
            >
              SEARCH HOME
            </button>
            <button
              onClick={() => onNavigate(getSearchUrl(url))}
              className="px-3 py-1.5 text-xs tracking-widest border border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.22)] text-muthur-secondary hover:border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.45)] transition-colors"
            >
              SEARCH TARGET
            </button>
            <button
              onClick={() => onNavigate('muthur://manual')}
              className="px-3 py-1.5 text-xs tracking-widest border border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.22)] text-muthur-secondary hover:border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.45)] transition-colors"
            >
              LOCAL MANUAL
            </button>
          </div>
        </div>
      </div>
    );
  }

  if (!doc) {
    return (
      <div className="flex-1 flex items-center justify-center p-5">
        <div className="font-mono text-center">
          <div className="text-muthur-primary text-sm tracking-[0.24em] opacity-65">WEB VIEW STANDBY</div>
          <button
            onClick={() => onNavigate(SEARCH_HOME)}
            className="mt-4 px-4 py-1.5 text-[11px] tracking-widest border border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.25)] text-muthur-secondary hover:text-muthur-primary hover:border-muthur-primary transition-colors"
          >
            OPEN SEARCH
          </button>
        </div>
      </div>
    );
  }

  return (
    <div ref={contentRef} className="flex-1 overflow-auto p-4 font-mono text-[14px] leading-relaxed scrollbar-thin">
      <div className="sticky top-0 z-10 mb-3 pb-2 border-b border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.1)] bg-[rgba(5,8,13,0.94)] backdrop-blur-xs">
        <div className="flex items-start justify-between gap-3">
          <div className="min-w-0">
            <div className="text-[10px] tracking-widest text-muthur-secondary opacity-45">
              {getUrlHost(doc.url)}
            </div>
            <div className="text-muthur-primary text-sm tracking-wider opacity-85 truncate">
              {doc.title}
            </div>
          </div>
          <div className="flex gap-1 shrink-0">
            <button
              onClick={() => fetchPage(doc.url || url)}
              className="text-[11px] text-muthur-secondary opacity-55 hover:opacity-100 border border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.2)] px-2 py-0.5"
            >
              RELOAD
            </button>
          </div>
        </div>
      </div>

      <div className="space-y-2">
        {doc.blocks.map((block, i) => (
          <BlockRenderer key={i} block={block} links={links} onLinkClick={onNavigate} />
        ))}
      </div>
    </div>
  );
}

interface LinkProps {
  links: ReadonlyMap<number, WebLink>;
  onLinkClick: (url: string) => void;
}

/** Page text with its links as buttons. */
function LinkedText({ text, links, onLinkClick }: LinkProps & { text: string }) {
  return (
    <>
      {splitLinks(text, links).map(({ text: part, link }, i) => (link ? (
        <button
          type="button"
          key={i}
          title={link.url}
          onClick={() => onLinkClick(link.url)}
          className="inline text-left text-muthur-primary underline decoration-dotted underline-offset-2 hover:decoration-solid"
        >
          {part}
        </button>
      ) : (
        <span key={i}>{part}</span>
      )))}
    </>
  );
}

function BlockRenderer({ block, links, onLinkClick }: LinkProps & { block: TextBlock }) {
  const linked = (text = '') => <LinkedText text={text} links={links} onLinkClick={onLinkClick} />;

  switch (block.type) {
    case 'Heading': {
      const sizes: Record<number, string> = {
        1: 'text-lg text-muthur-primary font-bold',
        2: 'text-base text-muthur-primary',
        3: 'text-sm text-muthur-primary',
        4: 'text-sm text-muthur-secondary',
        5: 'text-xs text-muthur-secondary',
        6: 'text-xs text-muthur-secondary opacity-70',
      };
      return (
        <div className={`${sizes[block.level || 1] || sizes[3]} tracking-wider uppercase`}>
          {block.text}
        </div>
      );
    }

    case 'Paragraph':
      return (
        <p className="text-muthur-secondary leading-relaxed whitespace-pre-wrap">{linked(block.text)}</p>
      );

    case 'Link':
      return (
        <button
          onClick={() => block.url && onLinkClick(block.url)}
          title={block.url}
          className="block text-muthur-primary underline decoration-dotted underline-offset-2 hover:decoration-solid text-left"
        >
          {block.text}
        </button>
      );

    case 'BulletList':
      return (
        <div className="pl-3 text-muthur-secondary">
          {block.items?.map((item, i) => (
            <div key={i} className="flex gap-2">
              <span className="text-muthur-primary opacity-50">-</span>
              <span className="whitespace-pre-wrap">{linked(item)}</span>
            </div>
          ))}
        </div>
      );

    case 'OrderedList':
      return (
        <div className="pl-3 text-muthur-secondary">
          {block.items?.map((item, i) => (
            <div key={i} className="flex gap-2">
              <span className="text-muthur-primary opacity-50 tabular-nums min-w-4 text-right">{i + 1}.</span>
              <span className="whitespace-pre-wrap">{linked(item)}</span>
            </div>
          ))}
        </div>
      );

    case 'CodeBlock':
      return (
        <pre className="bg-[rgba(var(--color-r),var(--color-g),var(--color-b),0.03)] border border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.1)] p-2 text-xs text-muthur-secondary overflow-x-auto">
          {block.code}
        </pre>
      );

    case 'Table':
      return (
        <div className="overflow-x-auto text-xs">
          <table className="border-collapse">
            {block.headers && block.headers.length > 0 && (
              <thead>
                <tr>
                  {block.headers.map((h, i) => (
                    <th key={i} className="text-left px-2 py-1 border-b border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.15)] text-muthur-primary">
                      {linked(h)}
                    </th>
                  ))}
                </tr>
              </thead>
            )}
            <tbody>
              {block.rows?.map((row, ri) => (
                <tr key={ri}>
                  {row.map((cell, ci) => (
                    <td key={ci} className="px-2 py-0.5 text-muthur-secondary border-b border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.05)]">
                      {linked(cell)}
                    </td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      );

    case 'Image':
      return <AsciiImage alt={block.alt || 'image'} url={block.url || ''} />;

    case 'BlockQuote':
      return (
        <div className="pl-3 border-l-2 border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.3)] text-muthur-secondary opacity-80 italic whitespace-pre-wrap">
          {linked(block.text)}
        </div>
      );

    case 'Separator':
      return <hr className="border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.15)] my-2" />;

    default:
      return null;
  }
}

interface ColorCell {
  ch: string;
  fg: [number, number, number];
  bg: [number, number, number];
}

interface ColorAsciiResult {
  rows: ColorCell[][];
  width: number;
  height: number;
}

function AsciiImage({ alt, url }: { alt: string; url: string }) {
  const [colorData, setColorData] = useState<ColorAsciiResult | null>(null);
  const [loading, setLoading] = useState(true);
  const [failed, setFailed] = useState(false);
  const [nearView, setNearView] = useState(false);
  const placeholderRef = useRef<HTMLDivElement>(null);

  // Convert pictures as they scroll into view; a long article has dozens.
  useEffect(() => {
    const element = placeholderRef.current;
    if (!element) return;
    const observer = new IntersectionObserver(([entry]) => {
      if (entry.isIntersecting) setNearView(true);
    }, { rootMargin: '300px' });
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  useEffect(() => {
    if (!nearView) return;

    invoke('render_image_color_ascii', { url })
      .then((result) => {
        setColorData(result as ColorAsciiResult);
        setLoading(false);
      })
      .catch(() => {
        setFailed(true);
        setLoading(false);
      });
  }, [url, nearView]);

  if (loading) {
    return (
      <div ref={placeholderRef} className="text-muthur-secondary opacity-40 text-xs py-1">
        [IMG: {alt}] rendering...
      </div>
    );
  }

  if (failed || !colorData) {
    return (
      <div className="text-muthur-secondary opacity-40 text-xs py-1">
        [IMG: {alt}]
      </div>
    );
  }

  return (
    <pre className="my-1 leading-none text-[6px] font-mono overflow-x-auto" style={{ letterSpacing: 0 }}>
      {colorData.rows.map((row, ri) => (
        <div key={ri} style={{ height: '1.1em', whiteSpace: 'nowrap' }}>
          {row.map((cell, ci) => (
            <span
              key={ci}
              style={{
                color: `rgb(${cell.fg[0]},${cell.fg[1]},${cell.fg[2]})`,
                backgroundColor: `rgb(${cell.bg[0]},${cell.bg[1]},${cell.bg[2]})`,
              }}
            >
              {cell.ch}
            </span>
          ))}
        </div>
      ))}
    </pre>
  );
}
