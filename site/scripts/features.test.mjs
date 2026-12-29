// The list on /features/ against the names in the source.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import * as written from '../src/data/features.mjs';
import { buildFeatures, states } from '../src/lib/features.mjs';

const json = (name) => JSON.parse(readFileSync(new URL(`../src/data/${name}.json`, import.meta.url), 'utf8'));
const source = { elements: json('elements'), properties: json('properties'), tree: json('tree') };

/** The errors after `change` has edited copies of the list and the source. */
function errorsAfter(change) {
  const list = structuredClone({ areas: written.areas, left: written.left });
  const names = structuredClone(source);
  const area = (id) => list.areas.find((entry) => entry.id === id);
  change({ list, names, area });
  return buildFeatures(list, names).errors;
}
const fails = (change, text) => {
  const errors = errorsAfter(change);
  assert.ok(errors.some((error) => error.includes(text)), `no error with "${text}" in:\n${errors.join('\n') || '(none)'}`);
};

test('every name of the source is on the page once, with a state it can have', () => {
  assert.deepEqual(errorsAfter(() => {}), []);
});

test('the counts are the entries', () => {
  const { areas, count, total } = buildFeatures(written, source);
  assert.equal(states.reduce((sum, state) => sum + count[state.key], 0), total);
  assert.equal(areas.reduce((sum, area) => sum + area.items.length, 0), total);
});

test('an element, a property, a shorthand or a component without a group fails', () => {
  fails(({ names }) => names.elements.elements.push({ tag: 'output' }), 'output is listed as missing, but the source has it');
  fails(({ names }) => names.elements.elements.push({ tag: 'widget' }), 'widget is in the source, but not on the page');
  fails(({ names }) => names.properties.properties.push({ property: 'new-one', group: 'Other' }), 'new-one is in the source');
  fails(({ names }) => names.tree.shorthands.push({ name: 'short', first: null }), 'short is in the source');
  fails(({ names }) => names.tree.components.push('Carousel'), 'Carousel');
  fails(({ names }) => names.tree.components.push('Knob'), 'Knob is in the source');
  fails(({ names }) => names.tree.svgElements.push('filter'), '<filter>');
  fails(({ names }) => names.tree.pseudoClasses.push('target'), ':target is "not yet", but the source has it');
});

test('a property of a known group and a part of a known component need no edit', () => {
  assert.deepEqual(
    errorsAfter(({ names }) => {
      names.properties.properties.push({ property: 'flex-new', group: 'Flexbox' });
      names.tree.shorthands.push({ name: 'flexes', first: 'flex-new' });
      names.tree.components.push('DialogOverlay');
    }),
    [],
  );
});

test('an entry that works and is not in the source fails', () => {
  fails(({ area }) => area('elements').groups[0].names.push('widget'), 'widget is listed, but the source has no such name');
  fails(({ area }) => area('properties').groups[0].also.push('gravity'), 'gravity is listed, but the source has no such name');
  fails(({ area }) => area('components').groups[0].names.push('Knob'), 'Knob is listed, but the source has no such name');
  fails(({ area }) => area('svg').groups[0].works.push('<blob>'), '<blob> works, but the source has no such name');
  fails(({ area }) => area('selectors').groups[1].works.push(':sleepy'), ':sleepy works, but the source has no such name');
  fails(({ names }) => (names.properties.properties = names.properties.properties.filter((row) => row.property !== 'position-anchor')), 'position-anchor');
});

test('duplicates, unknown states and missing notes fail', () => {
  fails(({ area }) => area('elements').groups[1].names.push('div'), '<div> is listed twice');
  fails(({ area }) => area('text').groups[0].works.push('WOFF2'), 'WOFF2 is listed twice');
  fails(({ area }) => (area('text').groups[0].soon = ['a font shop']), 'unknown state or key "soon"');
  fails(({ area }) => (area('elements').someday = { video: 'x' }), 'unknown state or key "someday"');
  fails(({ area }) => (area('platforms').groups[0].partly = ['macOS 27']), 'needs a note');
  fails(({ area }) => (area('elements').partly.widget = 'x'), 'widget has a state or a note, but is not on the page');
  fails(({ list }) => (list.areas[1].id = 'elements'), 'used twice');
  fails(({ area }) => (area('layout').find.masonry = 'x'), 'masonry has other words for the search, but is not on the page');
});
