import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { test } from 'node:test';
import { downloads, targets } from '../src/lib/downloads.mjs';

const base = 'https://github.com/build-with-div/div/releases/download/skia-0.97.2-1/';
function file(name) {
  return { name, url: base + name, bytes: name.length, sha256: createHash('sha256').update(name).digest('hex') };
}
const records = targets.map(([target]) => ({
  target,
  skia: file(`skia-binaries-01234567890123456789-${target}-pdf.tar.gz`),
}));

test('no links until all five Skia archives have been approved', () => {
  assert.deepEqual(downloads([]), []);
  assert.equal(downloads(records).length, 5);
  assert.throws(() => downloads(records.slice(1)));
  assert.throws(() => downloads([...records.slice(1), records[1]]));
  const mixed = structuredClone(records);
  mixed[1].skia.name = mixed[1].skia.name.replace('012345', 'abcdef');
  assert.throws(() => downloads(mixed));
  const withCli = structuredClone(records);
  withCli[0].cli = file('div.zip');
  assert.throws(() => downloads(withCli));
  for (const bad of [{ name: '../div.zip' }, { bytes: -1 }, { sha256: 'a' }]) {
    const copy = structuredClone(records);
    Object.assign(copy[0].skia, bad);
    assert.throws(() => downloads(copy));
  }
});

test('links must name a single pinned Div release and match the exact archive', () => {
  const valid = records[1].skia.url;
  for (const url of [undefined, valid.replace('github.com', 'example.org'),
    valid.replace('/div/', '/repo/'), valid.replace('skia-0.97.2-1', 'latest'),
    valid.replace('0.97.2-1', '0.97.2-2'), valid + '?other', records[2].skia.url]) {
    const copy = structuredClone(records);
    copy[1].skia.url = url;
    assert.throws(() => downloads(copy), /GitHub release/);
  }
  assert.equal(downloads(records)[1].skia.url, valid);
});
