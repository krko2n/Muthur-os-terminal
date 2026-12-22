const test = require('node:test');
const assert = require('node:assert/strict');
const { loadTs } = require('../helpers/load-ts.cjs');

const feeds = loadTs('src/core/globeFeeds.ts');

const feature = (mag, coordinates, place = 'somewhere') => ({
  properties: { mag, place, time: 1_000_000 },
  geometry: { coordinates },
});

test('quakes come strongest first and broken entries are skipped', () => {
  const raw = JSON.stringify({
    features: [feature(4.6, [10, 20, 5]), feature(null, [1, 2]), feature(6.1, [-70, -20, 30], 'Chile'), feature(5, null)],
  });
  assert.deepEqual(feeds.parseQuakes(raw).map((q) => [q.magnitude, q.lat, q.lng]), [[6.1, -20, -70], [4.6, 20, 10]]);
  assert.deepEqual(feeds.parseQuakes('{}'), []);
  assert.throws(() => feeds.parseQuakes('<html>'), SyntaxError);
});

test('quakes and the station are described in plain words', () => {
  const now = 10 * 3_600_000;
  const quake = { lat: 0, lng: 0, magnitude: 5.04, place: 'Tonga', time: now - 3 * 3_600_000 };
  assert.equal(feeds.describeQuake(quake, now), 'M5.0 Tonga, 3 h ago');
  assert.equal(feeds.timeAgo(now - 25 * 60_000, now), '25 min ago');
  assert.equal(feeds.timeAgo(now + 5000, now), 'just now', 'a clock that is behind must not show negative time');
  const station = feeds.parseStation('{"latitude":-11.16,"longitude":-22.64,"altitude":416.05,"velocity":27590.7}');
  assert.equal(feeds.describeStation(station), 'ISS 11.2S 22.6W, 416 km up, 27,591 km/h');
  assert.throws(() => feeds.parseStation('{"error":"busy"}'));
});

test('the facing rotation brings a longitude to the front', () => {
  for (const lng of [-170, -90, 0, 14.4, 90, 179]) {
    const [x, , z] = feeds.onSphere(0, lng, 1);
    const angle = feeds.facingRotation(lng);
    const front = -x * Math.sin(angle) + z * Math.cos(angle);
    assert.ok(Math.abs(front - 1) < 1e-9, `longitude ${lng} ends up at depth ${front}`);
  }
});
