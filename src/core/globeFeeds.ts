// Live data for the globe: earthquakes (USGS) and the space station.
// No React, no network: covered by unit tests.

export const QUAKES_URL = 'https://earthquake.usgs.gov/earthquakes/feed/v1.0/summary/4.5_day.geojson';
export const ISS_URL = 'https://api.wheretheiss.at/v1/satellites/25544';

export interface Quake {
  lat: number;
  lng: number;
  magnitude: number;
  place: string;
  /** Milliseconds since 1970. */
  time: number;
}

export interface StationPosition {
  lat: number;
  lng: number;
  altitudeKm: number;
  speedKmh: number;
}

const isNumber = (value: unknown): value is number => typeof value === 'number' && Number.isFinite(value);

/** Strongest first. Entries without a position or magnitude are skipped. */
export function parseQuakes(raw: string): Quake[] {
  const features: any[] = JSON.parse(raw)?.features ?? [];
  return features
    .map((feature) => ({
      lng: feature?.geometry?.coordinates?.[0],
      lat: feature?.geometry?.coordinates?.[1],
      magnitude: feature?.properties?.mag,
      place: String(feature?.properties?.place ?? 'Unknown location'),
      time: feature?.properties?.time ?? 0,
    }))
    .filter((quake) => isNumber(quake.lat) && isNumber(quake.lng) && isNumber(quake.magnitude))
    .sort((a, b) => b.magnitude - a.magnitude);
}

export function parseStation(raw: string): StationPosition {
  const data = JSON.parse(raw);
  if (!isNumber(data?.latitude) || !isNumber(data?.longitude)) throw new Error('No station position');
  return {
    lat: data.latitude,
    lng: data.longitude,
    altitudeKm: Math.round(data.altitude ?? 0),
    speedKmh: Math.round(data.velocity ?? 0),
  };
}

/** "just now", "25 min ago", "3 h ago". */
export function timeAgo(time: number, now: number): string {
  const minutes = Math.floor(Math.max(0, now - time) / 60_000);
  if (minutes < 1) return 'just now';
  if (minutes < 60) return `${minutes} min ago`;
  return `${Math.floor(minutes / 60)} h ago`;
}

export function describeQuake(quake: Quake, now: number): string {
  return `M${quake.magnitude.toFixed(1)} ${quake.place}, ${timeAgo(quake.time, now)}`;
}

export function describeStation(position: StationPosition): string {
  const lat = `${Math.abs(position.lat).toFixed(1)}${position.lat >= 0 ? 'N' : 'S'}`;
  const lng = `${Math.abs(position.lng).toFixed(1)}${position.lng >= 0 ? 'E' : 'W'}`;
  return `ISS ${lat} ${lng}, ${position.altitudeKm} km up, ${position.speedKmh.toLocaleString('en-US')} km/h`;
}

/** Point on a sphere; matches the orientation of the bundled world map. */
export function onSphere(lat: number, lng: number, radius: number): [number, number, number] {
  const phi = ((90 - lat) * Math.PI) / 180;
  const theta = ((lng + 180) * Math.PI) / 180;
  return [
    -radius * Math.sin(phi) * Math.cos(theta),
    radius * Math.cos(phi),
    radius * Math.sin(phi) * Math.sin(theta),
  ];
}

/** Rotation about the vertical axis that turns a longitude to the viewer. */
export function facingRotation(lng: number): number {
  const [x, , z] = onSphere(0, lng, 1);
  return Math.atan2(-x, z);
}
