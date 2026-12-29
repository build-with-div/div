import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { test } from 'node:test';
import { pageOf } from '../src/lib/element-pages.mjs';

const site = new URL('../', import.meta.url);
const { elements } = JSON.parse(readFileSync(new URL('src/data/elements.json', site), 'utf8'));

test('every element that Div makes has a reference page', () => {
  for (const { tag } of elements) {
    const page = pageOf[tag];
    assert.ok(page, `no reference page for ${tag}`);
    assert.ok(existsSync(new URL(`src/content/docs/elements/${page}.mdx`, site)), `${tag}: no page ${page}`);
  }
});

test('every tag of a reference page is one that Div makes', () => {
  const known = new Set(elements.map(({ tag }) => tag));
  assert.deepEqual(Object.keys(pageOf).filter((tag) => !known.has(tag)), []);
});
