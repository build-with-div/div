import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { downloads, targets } from '../src/lib/downloads.mjs';
import { version } from '../src/lib/project.mjs';
import { stage } from './stage-downloads.mjs';

function file(name) {
  return { name, bytes: name.length, sha256: createHash('sha256').update(name).digest('hex') };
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

test('a corrupt download prevents the entire rollout', (t) => {
  const dir = mkdtempSync(join(tmpdir(), 'div-download-test-'));
  t.after(() => rmSync(dir, { recursive: true }));
  const dest = join(dir, 'public');
  const files = records.map(row => row.skia);
  for (const f of files) writeFileSync(join(dir, f.name), f.name);
  const last = files.at(-1);
  writeFileSync(join(dir, last.name), 'x'.repeat(last.bytes));
  assert.throws(() => stage(records, dir, dest), /differs/);
  assert.equal(existsSync(dest), false);
  writeFileSync(join(dir, last.name), last.name);
  stage(records, dir, dest);
  for (const f of files) {
    assert.equal(readFileSync(join(dest, version, f.name), 'utf8'), f.name);
    assert.equal(readFileSync(join(dest, version, f.name + '.sha256'), 'utf8'), `${f.sha256}  ${f.name}\n`);
  }
});
