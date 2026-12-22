import { useCallback, useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { playSound } from '../../audio';
import { formatBytes } from '../../core/metrics';
import { offlinePackCommand } from '../../core/offlinePack';
import type { InterfaceSettings, OfflinePackSettings } from '../../theme';
import { StorageIcon } from '../SystemIcons';
import MapViewer, { type OfflineMap } from './MapViewer';
import { Button, Fact, Note, Section, Switch, TextField } from './ui';

type ModuleId = 'ai' | 'wiki' | 'maps';

interface PackStatus {
  path: string;
  status: 'missing' | 'current' | 'stale';
  version: string;
  updatedAt?: string;
  sizeBytes: number;
  modules: Record<ModuleId, boolean>;
  maps: OfflineMap[];
}

const MODULES: Array<{ id: ModuleId; title: string; body: string }> = [
  { id: 'ai', title: 'AI MODEL', body: 'Runs on this machine with Ollama. About 2 GB.' },
  { id: 'wiki', title: 'WIKIPEDIA', body: 'A ZIM archive from the address below.' },
  { id: 'maps', title: 'MAPS', body: 'An MBTiles file from the address below.' },
];

const STATUS_TEXT = { missing: 'NOT INSTALLED', current: 'UP TO DATE', stale: 'UPDATE AVAILABLE' };

export default function OfflineTab({ settings, onSettingsChange }: { settings: InterfaceSettings; onSettingsChange: (patch: Partial<InterfaceSettings>) => void }) {
  const wanted = settings.offlinePack;
  const update = (patch: Partial<OfflinePackSettings>) => onSettingsChange({ offlinePack: { ...wanted, ...patch, enabled: true } });
  const [pack, setPack] = useState<PackStatus | null>(null);
  const [error, setError] = useState('');

  const refresh = useCallback(() => {
    invoke<PackStatus>('get_offline_pack_status').then(
      (status) => { setPack(status); setError(''); },
      (reason) => setError(String(reason)),
    );
  }, []);
  useEffect(refresh, [refresh]);

  const installed = MODULES.filter(({ id }) => pack?.modules[id]).map(({ title }) => title);

  return (
    <div className="grid grid-cols-2 gap-[1.4em] min-h-full">
      <div className="flex flex-col gap-[1.2em] min-w-0">
        <Section icon={<StorageIcon size={14} />} title="OFFLINE PACK">
          <div className="grid grid-cols-2 gap-[0.5em]">
            <Fact label="STATUS" value={error || (pack ? STATUS_TEXT[pack.status] : 'CHECKING...')} />
            <Fact label="SIZE" value={formatBytes(pack?.sizeBytes ?? 0)} />
          </div>
          <Fact label="INSTALLED" value={installed.join(', ') || 'Nothing yet'} />
          <Note>The survival field notes and the MUTHUR manual are always there. Search them with <span className="text-muthur-primary">wiki water</span> in the AI panel.</Note>
        </Section>
        <Section title="WHAT TO INSTALL">
          <div className="grid gap-[0.5em]">
            {MODULES.map(({ id, title, body }) => (
              <Switch key={id} title={title} body={body} on={wanted[id]} onClick={() => update({ [id]: !wanted[id] })} />
            ))}
          </div>
          {wanted.ai && <TextField label="AI model" value={wanted.aiModel} onChange={(aiModel) => update({ aiModel })} />}
          {wanted.wiki && <TextField label="Wiki address" value={wanted.wikiUrl} placeholder="https://download.kiwix.org/zim/....zim" onChange={(wikiUrl) => update({ wikiUrl })} />}
          {wanted.maps && <TextField label="Map address" value={wanted.mapUrl} placeholder="https://.../region.mbtiles" onChange={(mapUrl) => update({ mapUrl })} />}
          {wanted.wiki && !wanted.wikiUrl && <Note>Pick an archive at library.kiwix.org and paste its download address. Reading it also needs the kiwix-tools package.</Note>}
          {wanted.maps && !wanted.mapUrl && <Note>Any raster MBTiles file works. You can also copy one into {pack?.path ?? 'the offline folder'}/maps yourself.</Note>}
          <div className="flex flex-wrap gap-[0.5em]">
            <Button
              primary
              onClick={() => {
                const action = pack?.status === 'stale' ? '--update' : '--install';
                window.dispatchEvent(new CustomEvent('terminal-command', { detail: { command: offlinePackCommand(wanted, action) } }));
                playSound('granted', 0.08);
              }}
            >
              {pack?.status === 'stale' ? 'UPDATE' : 'INSTALL'}
            </Button>
            <Button onClick={() => { refresh(); playSound('scan', 0.06); }}>REFRESH</Button>
            {pack && pack.status !== 'missing' && (
              <Button onClick={() => window.dispatchEvent(new CustomEvent('cwd-change', { detail: pack.path }))}>SHOW FILES</Button>
            )}
          </div>
          <Note>Install types the command into your shell. Nothing is downloaded until you press Enter and answer its questions.</Note>
        </Section>
      </div>
      <Section title="MAP" className="flex-1">
        <MapViewer maps={pack?.maps ?? []} />
        <Note>Drag to move, scroll or double-click to zoom. The world outline always works offline; installed maps add streets and terrain.</Note>
      </Section>
    </div>
  );
}
