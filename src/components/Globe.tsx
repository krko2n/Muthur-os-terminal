import { Component, useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { Canvas, useFrame, useThree } from '@react-three/fiber';
import * as THREE from 'three';
import { feature } from 'topojson-client';
import { invoke } from '@tauri-apps/api/core';
import { playSound } from '../audio';
import {
  describeQuake, describeStation, facingRotation, ISS_URL, onSphere, parseQuakes, parseStation, QUAKES_URL,
  type Quake, type StationPosition,
} from '../core/globeFeeds';
import { useSafeRender } from '../hooks/useSafeRender';
import { useThemeAccent } from '../hooks/useThemeAccent';
import { GAME_REGISTRY } from './games';

class WebGLErrorBoundary extends Component<{ children: ReactNode; fallback: ReactNode }, { hasError: boolean }> {
  state = { hasError: false };
  static getDerivedStateFromError() { return { hasError: true }; }
  render() { return this.state.hasError ? this.props.fallback : this.props.children; }
}

// Probe once and cache. Creating a probe context on every render leaks WebGL
// contexts; browsers cap them (~16) and evict the oldest, which eventually
// kills the globe's real renderer.
let webglAvailable: boolean | null = null;

export function isWebGLAvailable(): boolean {
  if (webglAvailable !== null) return webglAvailable;
  try {
    const canvas = document.createElement('canvas');
    const gl = (canvas.getContext('webgl2') || canvas.getContext('webgl')) as WebGLRenderingContext | null;
    webglAvailable = !!gl;
    gl?.getExtension('WEBGL_lose_context')?.loseContext();
  } catch {
    webglAvailable = false;
  }
  return webglAvailable;
}

type GlobeMode = 'quakes' | 'station';

const RADIUS = 2;
const QUAKE_REFRESH_MS = 10 * 60_000;
const STATION_REFRESH_MS = 10_000;
const TRAIL_LENGTH = 90;

// Fades everything on the far side, so the globe reads as solid without
// drawing a sphere.
const FACING = `
  varying float vFacing;
  float facing(vec3 local) {
    vec4 world = modelMatrix * vec4(local, 1.0);
    return dot(normalize(world.xyz), normalize(cameraPosition - world.xyz));
  }
`;
const LINE_VERTEX = `${FACING}
  void main() {
    vFacing = facing(position);
    gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0);
  }
`;
const LINE_FRAGMENT = `
  uniform vec3 uColor;
  uniform float uOpacity;
  varying float vFacing;
  void main() {
    if (vFacing < 0.0) discard;
    gl_FragColor = vec4(uColor, smoothstep(0.0, 0.15, vFacing) * uOpacity);
  }
`;
const POINT_VERTEX = `${FACING}
  attribute float size;
  uniform float uPulse;
  void main() {
    vFacing = facing(position);
    gl_PointSize = size * uPulse;
    gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0);
  }
`;
const POINT_FRAGMENT = `
  uniform vec3 uColor;
  varying float vFacing;
  void main() {
    if (vFacing < 0.02) discard;
    float d = length(gl_PointCoord - 0.5) * 2.0;
    if (d > 1.0) discard;
    float core = 1.0 - smoothstep(0.25, 0.4, d);
    float ring = smoothstep(0.7, 0.8, d) * (1.0 - smoothstep(0.92, 1.0, d));
    gl_FragColor = vec4(uColor, max(core, ring * 0.8));
  }
`;

type Position = [number, number, number];

/** Joins many outlines into one list of segments: one draw call for all. */
function toSegments(outlines: Position[][]): Float32Array {
  const count = outlines.reduce((sum, line) => sum + Math.max(0, line.length - 1), 0);
  const data = new Float32Array(count * 6);
  let at = 0;
  for (const line of outlines) {
    for (let i = 1; i < line.length; i++) {
      data.set(line[i - 1], at);
      data.set(line[i], at + 3);
      at += 6;
    }
  }
  return data;
}

function gridOutlines(): Position[][] {
  const steps = Array.from({ length: 73 }, (_, i) => i * 5);
  const parallels = [-75, -60, -45, -30, -15, 0, 15, 30, 45, 60, 75].map((lat) => steps.map((lng) => onSphere(lat, lng - 180, RADIUS)));
  const meridians = Array.from({ length: 24 }, (_, i) => i * 15 - 180)
    .map((lng) => Array.from({ length: 37 }, (_, i) => onSphere(i * 5 - 90, lng, RADIUS)));
  return [...parallels, ...meridians];
}

function Lines({ segments, color, opacity, reveal }: { segments: Float32Array; color: string; opacity: number; reveal?: boolean }) {
  const geometry = useMemo(() => {
    const next = new THREE.BufferGeometry();
    next.setAttribute('position', new THREE.BufferAttribute(segments, 3));
    if (reveal) next.setDrawRange(0, 0);
    return next;
  }, [segments, reveal]);
  const uniforms = useMemo(() => ({ uColor: { value: new THREE.Color() }, uOpacity: { value: opacity } }), [opacity]);
  uniforms.uColor.value.set(color);
  useEffect(() => () => geometry.dispose(), [geometry]);

  // Draws the outlines in over about a second and a half.
  useFrame((_, delta) => {
    const total = segments.length / 3;
    const drawn = geometry.drawRange.count;
    if (!reveal || drawn >= total) return;
    const step = Math.ceil((total * Math.min(delta, 0.25)) / 1.5 / 2) * 2;
    geometry.setDrawRange(0, Math.min(total, drawn + step));
  });

  return (
    <lineSegments geometry={geometry}>
      <shaderMaterial vertexShader={LINE_VERTEX} fragmentShader={LINE_FRAGMENT} uniforms={uniforms} transparent depthWrite={false} />
    </lineSegments>
  );
}

function Markers({ points, color }: { points: Array<{ position: Position; size: number }>; color: string }) {
  const geometry = useMemo(() => {
    const next = new THREE.BufferGeometry();
    next.setAttribute('position', new THREE.BufferAttribute(new Float32Array(points.flatMap((point) => point.position)), 3));
    next.setAttribute('size', new THREE.BufferAttribute(new Float32Array(points.map((point) => point.size)), 1));
    return next;
  }, [points]);
  const uniforms = useMemo(() => ({ uColor: { value: new THREE.Color() }, uPulse: { value: 1 } }), []);
  uniforms.uColor.value.set(color);
  useEffect(() => () => geometry.dispose(), [geometry]);
  useFrame(({ clock }) => {
    uniforms.uPulse.value = 1 + 0.12 * Math.sin(clock.elapsedTime * 3);
  });

  return (
    <points geometry={geometry}>
      <shaderMaterial vertexShader={POINT_VERTEX} fragmentShader={POINT_FRAGMENT} uniforms={uniforms} transparent depthWrite={false} />
    </points>
  );
}

/** Draws at a fixed pace instead of on every screen refresh. */
function Pace({ fps }: { fps: number }) {
  const invalidate = useThree((state) => state.invalidate);
  useEffect(() => {
    const timer = window.setInterval(() => {
      if (!document.hidden) invalidate();
    }, 1000 / fps);
    return () => window.clearInterval(timer);
  }, [fps, invalidate]);
  return null;
}

interface SceneProps {
  land: Float32Array;
  mode: GlobeMode;
  quakes: Quake[];
  trail: StationPosition[];
}

function Scene({ land, mode, quakes, trail }: SceneProps) {
  const accent = useThemeAccent();
  const group = useRef<THREE.Group>(null);
  const grid = useMemo(() => toSegments(gridOutlines()), []);
  const station = trail[trail.length - 1];

  useFrame((_, delta) => {
    const globe = group.current;
    if (!globe) return;
    if (mode === 'station' && station) {
      // Turn to the station by the shortest way and stay with it.
      const target = facingRotation(station.lng);
      const gap = Math.atan2(Math.sin(target - globe.rotation.y), Math.cos(target - globe.rotation.y));
      globe.rotation.y += gap * Math.min(1, delta * 2);
    } else {
      globe.rotation.y += Math.min(delta, 0.5) * 0.06;
    }
  });

  const quakeMarkers = useMemo(() => quakes.slice(0, 80).map((quake) => ({
    position: onSphere(quake.lat, quake.lng, RADIUS * 1.01),
    size: 7 + Math.max(0, quake.magnitude - 4.5) * 7,
  })), [quakes]);
  const stationMarker = useMemo(() => (station ? [{ position: onSphere(station.lat, station.lng, RADIUS * 1.08), size: 16 }] : []), [station]);
  const track = useMemo(() => toSegments([trail.map((point) => onSphere(point.lat, point.lng, RADIUS * 1.08))]), [trail]);

  return (
    <group ref={group} rotation={[0, facingRotation(10), 0]}>
      <Lines segments={grid} color={accent} opacity={0.08} />
      <Lines segments={land} color={accent} opacity={0.75} reveal />
      {mode === 'quakes' && quakeMarkers.length > 0 && <Markers points={quakeMarkers} color="#ff4b3b" />}
      {mode === 'station' && track.length > 0 && <Lines segments={track} color="#48ddff" opacity={0.9} />}
      {mode === 'station' && stationMarker.length > 0 && <Markers points={stationMarker} color="#48ddff" />}
    </group>
  );
}

/** Runs `load` now and at every interval; reports whether the last try worked. */
function useFeed(active: boolean, intervalMs: number, load: () => Promise<void>) {
  const [reachable, setReachable] = useState<boolean | null>(null);
  const refresh = useCallback(() => load().then(() => setReachable(true), () => setReachable(false)), [load]);
  useEffect(() => {
    if (!active) return;
    void refresh();
    const timer = window.setInterval(refresh, intervalMs);
    return () => window.clearInterval(timer);
  }, [active, intervalMs, refresh]);
  return { reachable, refresh };
}

export default function Globe() {
  const safeRender = useSafeRender();
  const [mode, setMode] = useState<GlobeMode>('quakes');
  const [land, setLand] = useState<Float32Array | null>(null);
  const [mapError, setMapError] = useState(false);
  const [quakes, setQuakes] = useState<Quake[]>([]);
  const [trail, setTrail] = useState<StationPosition[]>([]);
  const [headline, setHeadline] = useState(0);

  useEffect(() => {
    fetch('/data/countries-110m.json')
      .then((response) => response.json())
      .then((topology) => {
        const countries = feature(topology, topology.objects.countries) as any;
        const outlines: Position[][] = countries.features.flatMap(({ geometry }: any) => (
          (geometry.type === 'Polygon' ? [geometry.coordinates] : geometry.coordinates)
            .flat()
            .map((ring: [number, number][]) => ring.map(([lng, lat]) => onSphere(lat, lng, RADIUS)))
        ));
        setLand(toSegments(outlines));
        playSound('scan', 0.15);
      })
      .catch((error) => {
        console.error('World map could not be loaded:', error);
        setMapError(true);
      });
  }, []);

  const loadQuakes = useCallback(async () => {
    setQuakes(parseQuakes(await invoke<string>('fetch_json', { url: QUAKES_URL })));
  }, []);
  const loadStation = useCallback(async () => {
    const position = parseStation(await invoke<string>('fetch_json', { url: ISS_URL }));
    setTrail((prev) => [...prev, position].slice(-TRAIL_LENGTH));
  }, []);
  const quakeFeed = useFeed(true, QUAKE_REFRESH_MS, loadQuakes);
  // The station service is only contacted while someone is looking at it.
  const stationFeed = useFeed(mode === 'station', STATION_REFRESH_MS, loadStation);

  // One headline at a time, strongest quake first.
  useEffect(() => {
    setHeadline(0);
    if (quakes.length < 2) return;
    const timer = window.setInterval(() => setHeadline((prev) => (prev + 1) % Math.min(quakes.length, 8)), 6000);
    return () => window.clearInterval(timer);
  }, [quakes]);

  const feed = mode === 'quakes' ? quakeFeed : stationFeed;
  const station = trail[trail.length - 1];
  let caption = 'CONTACTING FEED...';
  if (mode === 'quakes' && quakes[headline]) caption = describeQuake(quakes[headline], Date.now());
  else if (mode === 'station' && station) caption = describeStation(station);
  else if (feed.reachable === false) caption = 'FEED OFFLINE, MAP ONLY';
  else if (feed.reachable && mode === 'quakes') caption = 'No quakes above M4.5 today';

  return (
    <div className="w-full h-full flex flex-col">
      <div className="flex-1 min-h-0">
        {land && isWebGLAvailable() ? (
          <WebGLErrorBoundary fallback={<GlobeNotice text="3D VIEW UNAVAILABLE" />}>
            <Canvas
              camera={{ position: [0, 0.9, 5.3], fov: 45 }}
              gl={{ alpha: true, antialias: !safeRender, powerPreference: 'low-power' }}
              style={{ background: 'transparent' }}
              frameloop="demand"
              dpr={1}
            >
              <Pace fps={safeRender ? 4 : 30} />
              <Scene land={land} mode={mode} quakes={quakes} trail={trail} />
            </Canvas>
          </WebGLErrorBoundary>
        ) : (
          <GlobeNotice text={mapError ? 'MAP FILE MISSING' : land ? '3D VIEW UNAVAILABLE' : 'LOADING MAP...'} />
        )}
      </div>

      <div
        className={`shrink-0 text-center text-[max(10.5px,1.15vh)] leading-snug truncate ${feed.reachable === false ? 'status-warn' : 'text-muthur-secondary'}`}
        title={mode === 'quakes' ? 'Earthquakes of the last 24 hours, magnitude 4.5 and up. Source: USGS' : 'Position of the International Space Station. Source: wheretheiss.at'}
      >
        {caption}
      </div>

      <div className="flex gap-[0.5vh] justify-center items-center shrink-0 pt-[0.6vh]">
        <GlobeButton label={quakes.length ? `QUAKES ${quakes.length}` : 'QUAKES'} active={mode === 'quakes'} onClick={() => { setMode('quakes'); playSound('switch', 0.08); }} />
        <GlobeButton label="STATION" active={mode === 'station'} onClick={() => { setMode('station'); playSound('orbit', 0.08); }} />
        <GlobeButton label="REFRESH" onClick={() => void feed.refresh()} />
      </div>
      <div className="flex gap-[0.5vh] justify-center items-center shrink-0 pt-[0.5vh]">
        {GAME_REGISTRY.map((game) => (
          <GlobeButton key={game.id} label={game.name} onClick={() => window.dispatchEvent(new CustomEvent('open-game', { detail: game.id }))} />
        ))}
      </div>
    </div>
  );
}

function GlobeNotice({ text }: { text: string }) {
  return <div className="flex items-center justify-center h-full text-[max(10.5px,1.2vh)] tracking-widest opacity-50">{text}</div>;
}

function GlobeButton({ label, active, onClick }: { label: string; active?: boolean; onClick: () => void }) {
  return (
    <button
      type="button"
      aria-pressed={active}
      onClick={onClick}
      className={`px-[0.8vh] py-[0.25vh] text-[max(10.5px,1.05vh)] font-mono border transition-colors whitespace-nowrap ${
        active
          ? 'border-muthur-primary text-muthur-primary bg-[rgba(var(--color-r),var(--color-g),var(--color-b),0.12)]'
          : 'border-[rgba(var(--color-r),var(--color-g),var(--color-b),0.2)] text-muthur-secondary opacity-70 hover:opacity-100 hover:border-muthur-primary'
      }`}
    >
      {label}
    </button>
  );
}
