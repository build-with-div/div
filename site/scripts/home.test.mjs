// The home page's drawings against the source they show: the labels of the
// dimension lines, the size of the pictures, and the squares.
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { test } from 'node:test';
import { app, example, tiles } from '../src/data/home.mjs';
import { apps, examples } from '../src/data/demos.mjs';
import * as written from '../src/data/features.mjs';
import { buildFeatures, states } from '../src/lib/features.mjs';
import { mosaic, pitch, size } from '../src/lib/mosaic.mjs';

const site = (path) => new URL(`../${path}`, import.meta.url);
const text = (path) => readFileSync(site(path), 'utf8').replace(/\r\n/g, '\n');
const json = (name) => JSON.parse(text(`src/data/${name}.json`));
const scenes = text('showcase/src/main.rs');

test('every gallery link points to a Rust example and each app has a still', () => {
  const ids = [...apps.map(({ id }) => id), ...examples.map(([id]) => id)];
  assert.equal(new Set(ids).size, ids.length);
  for (const id of ids) {
    assert.ok(existsSync(site(`../examples/rust/${id}/src/main.rs`)), id);
  }
  for (const { id, guide } of apps) {
    assert.ok(existsSync(site(`src/assets/showcase/demo-${id}.png`)), id);
    if (guide) assert.ok(existsSync(site(`src/content/docs/docs/guides/${guide}.mdx`)), guide);
  }
});

test('the four demo recordings are animated WebPs with matching still dimensions', () => {
  for (const { id } of apps.slice(0, 4)) {
    const path = `src/assets/showcase/demo-${id}`;
    const png = readFileSync(site(`${path}.png`));
    const webp = readFileSync(site(`${path}.webp`));
    assert.equal(webp.toString('ascii', 8, 16), 'WEBPVP8X', id);
    assert.ok(webp[20] & 2, id);
    assert.equal(webp.readUIntLE(24, 3) + 1, png.readUInt32BE(16), id);
    assert.equal(webp.readUIntLE(27, 3) + 1, png.readUInt32BE(20), id);
  }
});

/** The source of a function of the scenes, up to the next one. */
function body(name) {
  const start = scenes.indexOf(`\nfn ${name}(`);
  assert.notEqual(start, -1, `no fn ${name} in showcase/src/main.rs`);
  return scenes.slice(start, scenes.indexOf('\n}\n', start));
}
const declares = (source, label) => {
  const [property, value] = label.split(': ');
  assert.ok(source.includes(`style:${property}="${value}"`), `the source has no ${label}`);
};
/** Width and height of a PNG in the pixels of its view: they are drawn at 2x. */
function view(name) {
  const data = readFileSync(site(`src/assets/showcase/${name}.png`));
  return [data.readUInt32BE(16) / 2, data.readUInt32BE(20) / 2];
}

test('the lines around the app have the lengths that its source declares', () => {
  for (const theme of ['light', 'dark']) assert.deepEqual(view(`app-${theme}`), [app.width, app.height]);
  assert.match(scenes, new RegExp(`name: "app",\\s+width: ${app.width}\\.0,\\s+height: ${app.height}\\.0,`));
  const [sidebar, rest, height, list, team] = app.dimensions;
  assert.equal(app.dimensions.length, 5);
  declares(body('Sidebar'), sidebar.label);
  for (const line of [rest, height, list, team]) declares(body('app'), line.label);
  for (const line of app.dimensions) {
    const pixels = /: (\d+)px$/.exec(line.label)?.[1];
    if (pixels) assert.equal(line.to - line.from, Number(pixels), line.label);
  }
  // The main part takes what the sidebar leaves; inside its padding of 24px
  // are the list, a gap of 16px and the team.
  assert.deepEqual([rest.from, rest.to], [sidebar.to, app.width]);
  declares(body('app'), 'padding: 24px');
  declares(body('app'), 'gap: 16px');
  assert.deepEqual([list.from, list.to], [sidebar.to + 24, team.from - 16]);
  assert.equal(team.to, app.width - 24);
});

test('the line above the card has the length that the code next to it declares', () => {
  assert.deepEqual(view('example-light'), [example.width, example.height]);
  const [card] = example.dimensions;
  declares(text('showcase/src/example.rs'), card.label);
  assert.equal(card.label, `width: ${card.to - card.from}px`);
  // The card is in the middle of the view.
  assert.equal(card.from, example.width - card.to);
});

test('every tile has its picture in both themes', () => {
  for (const { name } of tiles) for (const theme of ['light', 'dark']) assert.ok(existsSync(site(`src/assets/showcase/${name}-${theme}.png`)), `${name}-${theme}.png`);
});

/** Reads the squares back from the lines of a mosaic. */
function squares({ lines }, columns) {
  const found = [];
  for (const [sign, path] of Object.entries(lines)) {
    for (const [, x, middle, length] of path.matchAll(/M(\d+) ([\d.]+)h(\d+)/g)) {
      const first = ((middle - size / 2) / pitch) * columns + x / pitch;
      for (let at = 0; at * pitch < Number(length); at++) {
        assert.equal(found[first + at], undefined, 'two squares in one place');
        found[first + at] = sign;
      }
    }
  }
  return found;
}

test('the mosaic has one square for each feature, in the order of the list', () => {
  const { areas, count, total } = buildFeatures(written, { elements: json('elements'), properties: json('properties'), tree: json('tree') });
  const sign = Object.fromEntries(states.map((state) => [state.key, state.sign]));
  const signs = areas.flatMap((area) => area.items.map((item) => sign[item.state]));
  assert.equal(signs.length, total);
  for (const columns of [36, 64]) {
    const drawing = mosaic(signs, columns);
    assert.deepEqual(squares(drawing, columns), signs);
    assert.equal(drawing.halves.split('z').length - 1, count.partly);
    assert.equal(drawing.dots.split('h0').length - 1, count.building);
    assert.equal(drawing.width, columns * pitch - (pitch - size));
    assert.equal(drawing.height, Math.ceil(total / columns) * pitch - (pitch - size));
  }
});

test('a run ends at the edge, and an unknown sign fails', () => {
  assert.deepEqual(mosaic(['w', 'w', 'w', 'n'], 2).lines, { w: 'M0 4.5h20M0 15.5h9', p: '', b: '', n: 'M11 15.5h9' });
  assert.throws(() => mosaic(['x'], 2), /no sign "x"/);
});
