const test = require('node:test');
const assert = require('node:assert/strict');
const { loadTs } = require('../helpers/load-ts.cjs');

const { panBy, project, unproject, visibleTiles, worldSize, zoomAt } = loadTs('src/core/mercator.ts');
const near = (a, b, text) => assert.ok(Math.abs(a - b) < 1e-6, `${text}: ${a} is not ${b}`);

test('places survive the trip to the map and back', () => {
  for (const place of [{ lat: 48.15, lng: 17.11 }, { lat: -33.9, lng: 151.2 }, { lat: 0, lng: 0 }]) {
    const { x, y } = project(place);
    const back = unproject(x, y);
    near(back.lat, place.lat, 'latitude');
    near(back.lng, place.lng, 'longitude');
  }
  near(project({ lat: 90, lng: 0 }).y, 0, 'the pole is cut off at the edge');
});

const view = { center: { lat: 48.15, lng: 17.11 }, zoom: 5, width: 600, height: 300 };

test('zooming keeps the place under the pointer still', () => {
  const at = (v, px, py) => {
    const c = project(v.center);
    return unproject(c.x + (px - v.width / 2) / worldSize(v.zoom), c.y + (py - v.height / 2) / worldSize(v.zoom));
  };
  const before = at(view, 90, 40);
  const zoomed = { ...view, zoom: 7, center: zoomAt(view, 7, 90, 40) };
  const after = at(zoomed, 90, 40);
  near(after.lat, before.lat, 'latitude');
  near(after.lng, before.lng, 'longitude');
});

test('dragging right shows what is further west, and stops at the edge', () => {
  assert.ok(panBy(view, 50, 0).lng < view.center.lng);
  near(panBy({ ...view, zoom: 1 }, 1e6, 0).lng, -180, 'edge');
});

test('tiles cover the view and use only the zoom levels the map has', () => {
  const tiles = visibleTiles(view, 0, 14);
  assert.ok(tiles.every((tile) => tile.zoom === 5));
  assert.ok(Math.min(...tiles.map((t) => t.left)) <= 0 && Math.max(...tiles.map((t) => t.left + t.size)) >= view.width);
  assert.ok(Math.min(...tiles.map((t) => t.top)) <= 0 && Math.max(...tiles.map((t) => t.top + t.size)) >= view.height);
  assert.ok(visibleTiles({ ...view, zoom: 9 }, 0, 6).every((tile) => tile.zoom === 6 && tile.size === 2048));
  // Nothing outside the world is requested when it is smaller than the view.
  assert.equal(visibleTiles({ ...view, zoom: 0, center: { lat: 0, lng: 0 } }, 0, 14).length, 1);
});
