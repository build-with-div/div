import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { tmpdir } from 'node:os';
import { spawnSync } from 'node:child_process';

test('stage all three crates and their search data only for the full preview', t => {
  const cwd = mkdtempSync(join(tmpdir(), 'div-rustdoc-'));
  t.after(() => rmSync(cwd, { recursive: true, force: true }));
  const script = fileURLToPath(new URL('./stage-api.mjs', import.meta.url));
  const src = join(cwd, 'rustdoc');
  const api = join(cwd, 'dist/api');
  const run = source => spawnSync(process.execPath, [script], {
    cwd, env: { ...process.env, DIV_RUSTDOC: source }, encoding: 'utf8',
  });
  assert.equal(run('').status, 0);
  assert.equal(existsSync(api), false);
  const crates = ['div', 'div_components', 'div_macros'];
  for (const name of [...crates, 'static.files', 'src', 'search.index']) {
    mkdirSync(join(src, name), { recursive: true });
  }
  mkdirSync(join(cwd, 'dist/reference/rust'), { recursive: true });
  const page = join(cwd, 'dist/reference/rust/index.html');
  writeFileSync(page, crates.map(c => `<a href="/api/${c}/">${c}</a>`).join(''));
  for (const c of crates.slice(0, 2)) writeFileSync(join(src, c, 'index.html'), c);
  assert.notEqual(run(src).status, 0);
  assert.equal(existsSync(api), false);
  writeFileSync(join(src, 'div_macros/index.html'), 'macros');
  const result = run(src);
  assert.equal(result.status, 0, result.stderr);
  for (const c of crates) assert.ok(existsSync(join(api, c, 'index.html')));
  assert.ok(existsSync(join(api, 'search.index')));
  assert.equal(existsSync(join(cwd, 'dist-cover')), false);
});
