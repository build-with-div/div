// The names of the property table against the names in the source.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { nameErrors, propertyNames } from './property-names.mjs';

const source = (names, internal = ['filter-blur']) => `
pub static PROPERTY_METADATA: &[PropertyMetadata] = &[
${[...names, ...internal]
  .map((name) => `    PropertyMetadata {\n        property: StyleProperty::X,\n        css_name: "${name}",\n        initial: "none",\n    },`)
  .join('\n')}
];
pub const INTERNAL_CSS_NAMES: &[&str] = &[
${internal.map((name) => `    "${name}",`).join('\n')}
];
`;
const table = (...names) => ({ properties: names.map((property) => ({ property })) });

test('the internal names are left out', () => {
  assert.deepEqual(propertyNames(source(['display', 'position'])), ['display', 'position']);
  assert.deepEqual(nameErrors(source(['display', 'position']), table('position', 'display')), []);
});

test('a new, a renamed and a removed property are found', () => {
  assert.deepEqual(nameErrors(source(['display', 'corner-shape']), table('display')), ['corner-shape is in div-style, but not in the table']);
  assert.deepEqual(nameErrors(source(['anchor-names']), table('anchor-name')), [
    'anchor-names is in div-style, but not in the table',
    'anchor-name is in the table, but not in div-style',
  ]);
  assert.deepEqual(nameErrors(source(['display']), table('display', 'zoom')), ['zoom is in the table, but not in div-style']);
  assert.deepEqual(nameErrors(source(['display'], []), table('display', 'filter-blur')), ['filter-blur is in the table, but not in div-style']);
});

test('a source without names or without its list of internal names is refused', () => {
  assert.throws(() => propertyNames(''), /repair property-names/);
  assert.throws(() => propertyNames(source(['display']).replace('INTERNAL_CSS_NAMES', 'INTERNAL')), /repair property-names/);
});
