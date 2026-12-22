import { useCallback, useEffect, useRef, useState } from 'react';
import { feature } from 'topojson-client';
import { invoke } from '@tauri-apps/api/core';
import { panBy, project, visibleTiles, worldSize, zoomAt, type GeoPoint, type View } from '../../core/mercator';
import { useThemeAccent } from '../../hooks/useThemeAccent';
import { Button, FRAME, INPUT } from './ui';

export interface OfflineMap {
  name: string;
  path: string;
  metadata?: { metadata?: Record<string, string>; zoomRange?: string };
}

const MIN_ZOOM = 0;
const MAX_ZOOM = 16;
/** Tiles kept in memory; enough for a few screens. */
const TILE_CACHE = 200;

let worldOutlines: Promise<Float64Array[]> | null = null;

/** Coastlines and borders that ship with MUTHUR, as map-square coordinates. */
function loadOutlines(): Promise<Float64Array[]> {
  worldOutlines ??= fetch('/data/countries-110m.json')
    .then((response) => response.json())
    .then((topology) => (feature(topology, topology.objects.countries) as any).features.flatMap(({ geometry }: any) => (
      (geometry.type === 'Polygon' ? [geometry.coordinates] : geometry.coordinates).flat().map((ring: [number, number][]) => {
        const points = new Float64Array(ring.length * 2);
        ring.forEach(([lng, lat], i) => {
          const { x, y } = project({ lat, lng });
          points[i * 2] = x;
          points[i * 2 + 1] = y;
        });
        return points;
      })
    )));
  return worldOutlines;
}

function zoomRange(map: OfflineMap | undefined): [number, number] {
  const [min, max] = (map?.metadata?.zoomRange ?? '').split(':').map(Number);
  return Number.isFinite(min) && Number.isFinite(max) ? [min, max] : [0, 14];
}

/** Where to look first: the middle the map file names, or Europe. */
function startingView(map: OfflineMap | undefined): { center: GeoPoint; zoom: number } {
  const [lng, lat, zoom] = (map?.metadata?.metadata?.center ?? '').split(',').map(Number);
  if (Number.isFinite(lng) && Number.isFinite(lat)) return { center: { lat, lng }, zoom: Number.isFinite(zoom) ? zoom : 6 };
  return { center: { lat: 30, lng: 12 }, zoom: 0.7 };
}

/**
 * Offline map. Draws the bundled world outlines, and the tiles of an installed
 * MBTiles map on top.
 */
export default function MapViewer({ maps }: { maps: OfflineMap[] }) {
  const accent = useThemeAccent();
  const frameRef = useRef<HTMLDivElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const [mapPath, setMapPath] = useState('');
  const map = maps.find((item) => item.path === mapPath) ?? maps[0];
  const [size, setSize] = useState({ width: 0, height: 0 });
  const [{ center, zoom }, setPlace] = useState(() => startingView(map));
  const [outlines, setOutlines] = useState<Float64Array[]>([]);
  const [error, setError] = useState('');
  const [, redraw] = useState(0);
  const tiles = useRef(new Map<string, ImageBitmap | null>());
  const drag = useRef<{ x: number; y: number } | null>(null);
  const view: View = { center, zoom, ...size };

  useEffect(() => {
    loadOutlines().then(setOutlines, () => setError('World outline could not be loaded.'));
    const observer = new ResizeObserver(([entry]) => setSize({ width: Math.round(entry.contentRect.width), height: Math.round(entry.contentRect.height) }));
    if (frameRef.current) observer.observe(frameRef.current);
    return () => observer.disconnect();
  }, []);

  useEffect(() => {
    tiles.current.clear();
    setError('');
    setPlace(startingView(map));
  }, [map?.path]);

  const requestTile = useCallback((path: string, tile: { zoom: number; x: number; y: number }, key: string) => {
    const cache = tiles.current;
    if (cache.size >= TILE_CACHE) cache.delete(cache.keys().next().value!);
    cache.set(key, null);
    invoke<ArrayBuffer>('read_map_tile', { path, ...tile })
      .then((bytes) => (bytes.byteLength ? createImageBitmap(new Blob([bytes])) : null))
      .then((image) => {
        if (!image || !cache.has(key)) return;
        cache.set(key, image);
        redraw((count) => count + 1);
      })
      .catch((reason) => setError(String(reason)));
  }, []);

  useEffect(() => {
    const canvas = canvasRef.current;
    const context = canvas?.getContext('2d');
    if (!canvas || !context || !size.width) return;
    canvas.width = size.width;
    canvas.height = size.height;

    if (map) {
      for (const tile of visibleTiles(view, ...zoomRange(map))) {
        const key = `${tile.zoom}/${tile.x}/${tile.y}`;
        const image = tiles.current.get(key);
        if (image) context.drawImage(image, tile.left, tile.top, tile.size + 0.5, tile.size + 0.5);
        else if (image === undefined) requestTile(map.path, { zoom: tile.zoom, x: tile.x, y: tile.y }, key);
      }
    }

    const scale = worldSize(zoom);
    const middle = project(center);
    const left = size.width / 2 - middle.x * scale;
    const top = size.height / 2 - middle.y * scale;
    context.strokeStyle = accent;

    // Grid every 30 degrees.
    context.globalAlpha = 0.15;
    context.lineWidth = 1;
    context.beginPath();
    for (let lng = -180; lng <= 180; lng += 30) {
      const x = left + project({ lat: 0, lng }).x * scale;
      context.moveTo(x, top);
      context.lineTo(x, top + scale);
    }
    for (let lat = -60; lat <= 60; lat += 30) {
      const y = top + project({ lat, lng: 0 }).y * scale;
      context.moveTo(left, y);
      context.lineTo(left + scale, y);
    }
    context.stroke();

    context.globalAlpha = map ? 0.45 : 0.9;
    context.beginPath();
    for (const ring of outlines) {
      for (let i = 0; i < ring.length; i += 2) {
        const x = left + ring[i] * scale;
        const y = top + ring[i + 1] * scale;
        // Countries that cross the date line continue on the other edge.
        if (i === 0 || Math.abs(ring[i] - ring[i - 2]) > 0.5) context.moveTo(x, y);
        else context.lineTo(x, y);
      }
    }
    context.stroke();
  });

  const zoomTo = (next: number, x = size.width / 2, y = size.height / 2) => {
    const clamped = Math.max(MIN_ZOOM, Math.min(MAX_ZOOM, next));
    setPlace({ center: zoomAt(view, clamped, x, y), zoom: clamped });
  };

  const pointer = (event: React.MouseEvent) => {
    const bounds = event.currentTarget.getBoundingClientRect();
    return { x: event.clientX - bounds.left, y: event.clientY - bounds.top };
  };

  return (
    <div className="flex flex-col gap-[0.6em] flex-1 min-h-[18em]">
      {maps.length > 0 && (
        <select aria-label="Installed map" value={map?.path} onChange={(event) => setMapPath(event.target.value)} className={INPUT}>
          {maps.map((item) => <option key={item.path} value={item.path}>{item.metadata?.metadata?.name || item.name}</option>)}
        </select>
      )}
      <div
        ref={frameRef}
        className={`relative flex-1 min-h-0 overflow-hidden ${FRAME} bg-[rgba(var(--color-r),var(--color-g),var(--color-b),0.03)] touch-none`}
        onPointerDown={(event) => {
          event.currentTarget.setPointerCapture(event.pointerId);
          drag.current = { x: event.clientX, y: event.clientY };
        }}
        onPointerMove={(event) => {
          if (!drag.current) return;
          const dx = event.clientX - drag.current.x;
          const dy = event.clientY - drag.current.y;
          drag.current = { x: event.clientX, y: event.clientY };
          setPlace((prev) => ({ ...prev, center: panBy({ ...prev, ...size }, dx, dy) }));
        }}
        onPointerUp={() => { drag.current = null; }}
        onPointerCancel={() => { drag.current = null; }}
        onDoubleClick={(event) => {
          const { x, y } = pointer(event);
          zoomTo(zoom + 1, x, y);
        }}
        onWheel={(event) => {
          const { x, y } = pointer(event);
          zoomTo(zoom - Math.sign(event.deltaY) * 0.5, x, y);
        }}
      >
        <canvas ref={canvasRef} className="absolute inset-0" />
        <span className="absolute left-1/2 top-1/2 w-[9px] h-[9px] -ml-[5px] -mt-[5px] border border-muthur-accent pointer-events-none" />
        {error && <span className="absolute left-[0.6em] right-[0.6em] bottom-[0.5em] text-[0.85em] status-warn pointer-events-none">{error}</span>}
      </div>
      <div className="flex items-center gap-[0.5em]">
        <Button onClick={() => zoomTo(zoom + 1)} title="Zoom in">+</Button>
        <Button onClick={() => zoomTo(zoom - 1)} title="Zoom out">-</Button>
        <Button onClick={() => setPlace(startingView(map))}>RESET</Button>
        <span className="ml-auto text-[0.9em] text-muthur-secondary tabular-nums">
          {Math.abs(center.lat).toFixed(2)}{center.lat >= 0 ? 'N' : 'S'} {Math.abs(center.lng).toFixed(2)}{center.lng >= 0 ? 'E' : 'W'} / Z{zoom.toFixed(1)}
        </span>
      </div>
    </div>
  );
}
