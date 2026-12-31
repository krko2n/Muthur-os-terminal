import { useState, useRef, useEffect } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { AIIcon } from './SystemIcons';
import { detectCommandRisks } from '../commandSafety';
import { resolveAddress } from '../core/webText';

interface Message {
  role: 'user' | 'assistant' | 'system' | 'warning';
  content: string;
}

interface OfflineWikiHit {
  title: string;
  source: string;
  snippet: string;
  score: number;
}

interface AIStatus {
  model: string;
  baseUrl: string;
  online: boolean;
  offlineArchive: boolean;
}

function formatOfflineHits(query: string, hits: OfflineWikiHit[]) {
  if (!hits.length) {
    return `Nothing about "${query}" in the offline archive. Try one word, or install more in Settings, Offline.`;
  }

  return [
    `From the offline archive, for "${query}":`,
    '',
    ...hits.slice(0, 3).map((hit, index) => [
      `[${index + 1}] ${hit.title}`,
      `Source: ${hit.source}`,
      hit.snippet,
    ].join('\n')),
  ].join('\n\n');
}

function createAIRequestId() {
  if (typeof crypto !== 'undefined' && crypto.randomUUID) {
    return crypto.randomUUID();
  }

  return `ai-${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`;
}

function errorMessage(error: unknown) {
  return error instanceof Error ? error.message : String(error);
}

function commandSuggestionMessages(response: string): Message[] {
  const suggestion: Message = {
    role: 'assistant',
    content: `COMMAND SUGGESTION - REVIEW BEFORE RUNNING:\n${response}`,
  };
  const risks = detectCommandRisks(response);
  if (!risks.length) {
    return [suggestion];
  }

  return [
    {
      role: 'warning',
      content: [
        'COMMAND RISK WARNING',
        ...risks.map(risk => `- ${risk}`),
        '',
        'Terminal commands run with your user privileges. Read every path and flag, prefer dry-run modes, and back up anything important before execution.',
        'MUTHUR never runs AI suggestions for you: type or paste the command yourself once you have checked it.',
      ].join('\n'),
    },
    suggestion,
  ];
}

export default function AIPanel() {
  const [messages, setMessages] = useState<Message[]>([
    { role: 'system', content: '# goal      suggest a command\nwiki topic  offline archive\nweb words   search the web\nfetch url   read a page here' },
  ]);
  const [input, setInput] = useState('');
  const [loading, setLoading] = useState(false);
  const [activeRequestId, setActiveRequestId] = useState<string | null>(null);
  const [status, setStatus] = useState<AIStatus | null>(null);
  const containerRef = useRef<HTMLDivElement>(null);
  const activeRequestRef = useRef<string | null>(null);

  useEffect(() => {
    // The first message is the instructions: show them from the top.
    if (containerRef.current && messages.length > 1) {
      containerRef.current.scrollTop = containerRef.current.scrollHeight;
    }
  }, [messages]);

  useEffect(() => {
    let cancelled = false;
    const refreshStatus = async () => {
      try {
        const result = await invoke('get_ai_status') as AIStatus;
        if (!cancelled) setStatus(result);
      } catch {
        if (!cancelled) setStatus(null);
      }
    };

    refreshStatus();
    const timer = window.setInterval(refreshStatus, 30000);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, []);

  const sendMessage = async () => {
    if (!input.trim() || loading) return;

    const userMessage = input.trim();
    let aiRequestId: string | null = null;
    setInput('');
    setMessages(prev => [...prev, { role: 'user', content: userMessage }]);
    setLoading(true);

    try {
      if (userMessage.startsWith('#')) {
        const context = userMessage.substring(1).trim();
        const response = await invoke('ai_suggest_command', { context }) as string;
        setMessages(prev => [...prev, ...commandSuggestionMessages(response)]);
      } else if (userMessage.startsWith('web ') || userMessage.startsWith('search ')) {
        // Results need clickable links, which the web tab has and this panel does not.
        const query = userMessage.replace(/^(web|search)\s+/, '');
        window.dispatchEvent(new CustomEvent('open-web', { detail: query }));
        setMessages(prev => [...prev, { role: 'system', content: `Results for "${query}" are in the new web tab.` }]);
      } else if (userMessage.startsWith('fetch ') || userMessage.startsWith('get ')) {
        // Direct URL fetch
        const url = resolveAddress(userMessage.replace(/^(fetch|get)\s+/, ''), '');
        try {
          const result = await invoke('fetch_url', { url }) as string;
          const truncated = result.slice(0, 3000);
          setMessages(prev => [...prev, {
            role: 'assistant',
            content: truncated
          }]);
        } catch (e) {
          setMessages(prev => [...prev, {
            role: 'system',
            content: `FETCH FAILED: ${e}`
          }]);
        }
      } else if (userMessage.startsWith('wiki ') || userMessage.startsWith('archive ') || userMessage.startsWith('survival ')) {
        const query = userMessage.replace(/^(wiki|archive|survival)\s+/, '');
        const hits = await invoke('search_offline_wiki', { query }) as OfflineWikiHit[];
        setMessages(prev => [...prev, {
          role: 'assistant',
          content: formatOfflineHits(query, hits)
        }]);
      } else {
        aiRequestId = createAIRequestId();
        activeRequestRef.current = aiRequestId;
        setActiveRequestId(aiRequestId);
        const response = await invoke('ai_chat', { message: userMessage, requestId: aiRequestId }) as string;
        if (activeRequestRef.current === aiRequestId) {
          setMessages(prev => [...prev, { role: 'assistant', content: response }]);
        }
      }
    } catch (error) {
      const errMsg = errorMessage(error);
      const wasStopped = errMsg.toLowerCase().includes('cancel');
      if (!aiRequestId || activeRequestRef.current === aiRequestId) {
        setMessages(prev => [...prev, {
          role: 'system',
          content: wasStopped
            ? 'AI REQUEST STOPPED BY OPERATOR.'
            : `${errMsg}${errMsg.includes('onnect') ? '\n\nThe local AI is not running. Start it with: ollama serve\nWithout AI, "wiki topic" still works.' : ''}`
        }]);
      }
    }

    if (!aiRequestId || activeRequestRef.current === aiRequestId) {
      activeRequestRef.current = null;
      setActiveRequestId(null);
      setLoading(false);
    }
  };

  const stopAIRequest = () => {
    const requestId = activeRequestRef.current;
    if (!requestId) return;

    activeRequestRef.current = null;
    setActiveRequestId(null);
    setLoading(false);
    setMessages(prev => [...prev, { role: 'system', content: 'AI REQUEST STOPPED BY OPERATOR.' }]);
    invoke('cancel_ai_request', { requestId }).catch(error => {
      setMessages(prev => [...prev, {
        role: 'system',
        content: `STOP SIGNAL FAILED: ${errorMessage(error)}`
      }]);
    });
  };

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault();
      sendMessage();
    }
  };

  return (
    <div className="flex flex-col min-h-0 flex-1">
      <div className="text-[max(10.5px,1.3vh)] tracking-widest opacity-60 mb-[0.5vh] flex items-center gap-[0.5vh]">
        <AIIcon size={14} />
        MUTHUR SURVIVAL AI
      </div>
      <div className="text-[max(10.5px,1.05vh)] text-muthur-secondary opacity-75 mb-[0.6vh] flex flex-wrap gap-x-[0.9vh] gap-y-[0.2vh]">
        <span className={status?.online ? 'status-ok' : ''}>{status?.online ? `LOCAL AI READY: ${status.model}` : 'LOCAL AI OFF, ARCHIVE SEARCH WORKS'}</span>
      </div>

      <div
        ref={containerRef}
        className="flex-1 overflow-y-auto min-h-0 scrollbar-thin space-y-[1vh]"
      >
        {messages.map((msg, i) => (
          <div
            key={i}
            className={`text-[max(11.5px,1.3vh)] leading-relaxed ${
              msg.role === 'user'
                ? 'text-muthur-primary'
                : msg.role === 'warning'
                ? 'text-muthur-warning border border-[rgba(255,170,0,0.32)] bg-[rgba(255,170,0,0.055)] px-[0.65vh] py-[0.45vh]'
                : msg.role === 'system'
                ? 'text-muthur-secondary opacity-80'
                : 'text-muthur-secondary'
            }`}
          >
            {msg.role === 'user' && <span className="opacity-40">&gt; </span>}
            {msg.role === 'assistant' && <span className="opacity-40 text-muthur-primary">MUTHUR: </span>}
            <span className="whitespace-pre-wrap wrap-break-word">{msg.content}</span>
          </div>
        ))}
        {loading && (
          <div className="flex items-center justify-between gap-[1vh]">
            <div className="text-[max(10.5px,1.3vh)] text-muthur-primary opacity-40 animate-pulse">
              PROCESSING QUERY...
            </div>
            {activeRequestId && (
              <button
                type="button"
                onClick={stopAIRequest}
                className="shrink-0 px-[0.8vh] py-[0.25vh] text-[max(10.5px,1vh)] border border-muthur-warning text-muthur-warning hover:bg-[rgba(255,170,0,0.12)] transition-colors"
              >
                STOP
              </button>
            )}
          </div>
        )}
      </div>

      <div className="mt-[0.5vh] shrink-0">
        <div className="flex gap-[0.5vh]">
          <input
            type="text"
            value={input}
            onChange={(e) => setInput(e.target.value)}
            onKeyDown={handleKeyDown}
            placeholder="Ask anything..."
            className="flex-1 bg-transparent border border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.2)] px-[0.5vh] py-[0.3vh] text-[max(10.5px,1.3vh)] text-muthur-primary focus:outline-hidden focus:border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.5)]"
            disabled={loading}
          />
          <button
            onClick={sendMessage}
            disabled={loading || !input.trim()}
            className="px-[1vh] text-[max(10.5px,1.3vh)] border border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.3)] text-muthur-primary hover:bg-[rgba(var(--color-r),var(--color-g),var(--color-b),0.1)] disabled:opacity-20 transition-colors"
          >
            &gt;
          </button>
        </div>
      </div>
    </div>
  );
}
