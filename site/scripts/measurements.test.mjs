import assert from 'node:assert/strict';
import test from 'node:test';
import { webMeasurements } from '../src/lib/measurements.mjs';
import data from '../src/data/support.json' with { type: 'json' };

test('the feature page counts each area once and preserves the source revision', () => {
  const rows = webMeasurements(data);
  assert.deepEqual(rows.map((row) => row.name),
    ['Main set of web layout tests', 'CSS grid tests', 'HTML dialog tests']);
  const totals = data.areas.flatMap((area) => Object.values(area.profiles));
  assert.equal(rows.reduce((n, row) => n + row.total, 0), totals.reduce((n, pair) => n + pair[1], 0));
  assert.equal(rows.reduce((n, row) => n + row.exact, 0), totals.reduce((n, pair) => n + pair[0], 0));
  assert.ok(rows.every((row) => row.commit === data.commit && row.date === data.date));
});

test('a missing scale or inconsistent page count stops the build', () => {
  const snapshot = structuredClone(data);
  const counts = snapshot.areas[0].profiles;
  const key = snapshot.profiles[1].name;
  counts[key][1] += 1;
  assert.throws(() => webMeasurements(snapshot), /Incomplete comparison/);
  delete counts[key];
  assert.throws(() => webMeasurements(snapshot), /Incomplete comparison/);
});
