// Web Mercator math for the local map viewer.
// No React, no canvas: covered by unit tests.

export const TILE_SIZE = 256;
/** Beyond this latitude the projection runs off to infinity. */
export const MAX_LATITUDE = 85.0511;

export interface GeoPoint {
  lat: number;
  lng: number;
}

/** Position in the world square: 0,0 is the north-west corner, 1,1 the south-east. */
export function project({ lat, lng }: GeoPoint): { x: number; y: number } {
  const clamped = Math.max(-MAX_LATITUDE, Math.min(MAX_LATITUDE, lat));
  const sin = Math.sin((clamped * Math.PI) / 180);
  return {
    x: (lng + 180) / 360,
    y: 0.5 - Math.log((1 + sin) / (1 - sin)) / (4 * Math.PI),
  };
}

export function unproject(x: number, y: number): GeoPoint {
  return {
    lat: (Math.atan(Math.sinh(Math.PI * (1 - 2 * y))) * 180) / Math.PI,
    lng: x * 360 - 180,
  };
}

export interface View {
  center: GeoPoint;
  zoom: number;
  width: number;
  height: number;
}

/** Pixels the whole world takes at this zoom. */
export function worldSize(zoom: number): number {
  return TILE_SIZE * 2 ** zoom;
}

/** The view moved by a drag, kept on the map. */
export function panBy(view: View, dx: number, dy: number): GeoPoint {
  const size = worldSize(view.zoom);
  const { x, y } = project(view.center);
  const clamp = (value: number) => Math.max(0, Math.min(1, value));
  return unproject(clamp(x - dx / size), clamp(y - dy / size));
}

/** Zooms while the place under the pointer stays where it is. */
export function zoomAt(view: View, zoom: number, pointerX: number, pointerY: number): GeoPoint {
  const offsetX = pointerX - view.width / 2;
  const offsetY = pointerY - view.height / 2;
  const { x, y } = project(view.center);
  const before = worldSize(view.zoom);
  const after = worldSize(zoom);
  const clamp = (value: number) => Math.max(0, Math.min(1, value));
  return unproject(clamp(x + offsetX / before - offsetX / after), clamp(y + offsetY / before - offsetY / after));
}

export interface TilePlacement {
  zoom: number;
  x: number;
  y: number;
  left: number;
  top: number;
  size: number;
}

/** The tiles that cover the view, taken from the zoom levels a map has. */
export function visibleTiles(view: View, minZoom: number, maxZoom: number): TilePlacement[] {
  const zoom = Math.max(minZoom, Math.min(maxZoom, Math.floor(view.zoom)));
  const count = 2 ** zoom;
  const size = worldSize(view.zoom) / count;
  const { x, y } = project(view.center);
  const originX = view.width / 2 - x * worldSize(view.zoom);
  const originY = view.height / 2 - y * worldSize(view.zoom);
  const range = (origin: number, length: number) => ({
    from: Math.max(0, Math.floor(-origin / size)),
    to: Math.min(count - 1, Math.floor((length - origin) / size)),
  });
  const columns = range(originX, view.width);
  const rows = range(originY, view.height);
  const tiles: TilePlacement[] = [];
  for (let row = rows.from; row <= rows.to; row++) {
    for (let column = columns.from; column <= columns.to; column++) {
      tiles.push({ zoom, x: column, y: row, left: originX + column * size, top: originY + row * size, size });
    }
  }
  return tiles;
}
