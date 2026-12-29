// Turns src/data/features.mjs and the generated name lists into what the page
// /features/ shows, and finds what is wrong with them. The page and the test
// (scripts/features.test.mjs) use the same function, so a list that fails the
// test does not build either.

/** The four counted states, in the order of the mosaic's key. */
export const states = [
  { key: 'works', sign: 'w', count: 'work', label: 'Works', param: 'works' },
  { key: 'partly', sign: 'p', count: 'partly work', label: 'Partly', param: 'partly' },
  { key: 'building', sign: 'b', count: 'in progress', label: 'In progress', param: 'in-progress' },
  { key: 'notYet', sign: 'n', count: 'not yet', label: 'Not yet', param: 'not-yet' },
];
const stateKeys = states.map((state) => state.key);
const groupKeys = new Set([...stateKeys, 'name', 'names', 'from', 'also', 'absent', 'find']);
const areaKeys = new Set(['id', 'name', 'intro', 'more', 'code', 'from', 'tags', 'ariaGroup', 'groups', 'hidden', 'notes', 'find', ...stateKeys]);

const has = (object, key) => Object.prototype.hasOwnProperty.call(object ?? {}, key);

/**
 * @param {{ areas: any[], left: any }} written  src/data/features.mjs
 * @param {{ elements: any, properties: any, tree: any }} source  the generated files
 */
export function buildFeatures({ areas, left }, { elements, properties, tree }) {
  const errors = [];
  const ids = new Set();

  const built = areas.map((area) => {
    const fail = (text) => errors.push(`${area.name}: ${text}`);
    if (ids.has(area.id)) fail(`the id ${area.id} is used twice`);
    ids.add(area.id);
    for (const key of Object.keys(area)) if (!areaKeys.has(key)) fail(`unknown state or key "${key}"`);

    /** The names the source has for this area, without decoration. */
    const known = knownNames(area, { elements, properties, tree });
    const shown = new Set();
    const usedExceptions = new Set();
    const searched = new Set();
    const placed = area.from === 'properties' ? placeProperties(area, { properties, tree }, fail) : null;

    const groups = area.groups.map((group) => {
      for (const key of Object.keys(group)) if (!groupKeys.has(key)) fail(`${group.name}: unknown state or key "${key}"`);
      const items = [];
      const add = (name, state, note, bare = null) => {
        // Other words that the search of the page finds this entry by.
        const key = bare ?? name;
        if (has(area.find, key)) searched.add(key);
        const find = [group.find, has(area.find, key) ? area.find[key] : ''].filter(Boolean).join(' ');
        items.push({ name, state, note: note ?? '', bare, find });
      };

      // Names from the source, each with the state of its exception.
      let names = group.names ?? [];
      if (placed) names = [...names, ...(placed.get(group) ?? [])];
      if (typeof group.from === 'string') names = [...names, ...tree[group.from]];
      for (const bare of names) {
        const state = ['partly', 'building', 'notYet'].find((key) => has(area[key], bare)) ?? 'works';
        if (state !== 'works') usedExceptions.add(bare);
        if (known && !known.has(bare)) fail(`${bare} is listed, but the source has no such name`);
        shown.add(bare);
        add(area.from === 'elements' ? `<${bare}>` : bare, state, area[state]?.[bare] ?? area.notes?.[bare], bare);
      }

      // Entries written with their state.
      for (const state of stateKeys) {
        for (const entry of group[state] ?? []) {
          const [name, note] = Array.isArray(entry) ? entry : [entry];
          add(name, state, note);
        }
      }

      // What Chrome has and the source must not have.
      for (const bare of group.absent ?? []) {
        if (known?.has(bare)) fail(`${bare} is listed as missing, but the source has it`);
        add(area.from === 'elements' ? `<${bare}>` : bare, 'notYet');
      }

      if (!items.length) fail(`${group.name} is empty`);
      for (const item of items) {
        if (['partly', 'building'].includes(item.state) && !item.note) fail(`${item.name} is "${item.state}" and needs a note that says what is missing`);
      }
      return { name: group.name, items };
    });

    const items = groups.flatMap((group) => group.items);
    const seen = new Set();
    for (const item of items) {
      if (!item.name.trim()) fail('an entry has no name');
      if (seen.has(item.name)) fail(`${item.name} is listed twice`);
      seen.add(item.name);
    }
    for (const key of ['partly', 'building', 'notYet', 'notes']) {
      for (const name of Object.keys(area[key] ?? {})) {
        if (key === 'notes' ? !shown.has(name) : !usedExceptions.has(name)) fail(`${name} has a state or a note, but is not on the page`);
      }
    }
    for (const name of Object.keys(area.find ?? {})) if (!searched.has(name)) fail(`${name} has other words for the search, but is not on the page`);
    if (known) for (const name of known) if (!shown.has(name) && !covered(area, name, shown)) fail(`${name} is in the source, but not on the page: give it a group in src/data/features.mjs`);
    checkSelectorsAndTags(area, items, tree, fail);
    return { ...area, groups, items, count: count(items) };
  });

  if (ids.has(left.id)) errors.push(`${left.name}: the id ${left.id} is used twice`);
  const total = built.reduce((sum, area) => sum + area.items.length, 0);
  return { areas: built, count: count(built.flatMap((area) => area.items)), total, errors };
}

const count = (items) => Object.fromEntries(stateKeys.map((key) => [key, items.filter((item) => item.state === key).length]));

const joined = (name) => name.replace(/ /g, '');

function knownNames(area, { elements, properties, tree }) {
  if (area.from === 'elements') return new Set(elements.elements.map((row) => row.tag));
  if (area.from === 'properties') {
    const hidden = new Set(area.hidden);
    return new Set(
      [...properties.properties.map((row) => row.property), ...tree.shorthands.map((row) => row.name), ...tree.spelled].filter((name) => !hidden.has(name)),
    );
  }
  if (area.from === 'components') {
    // "Alert Dialog" stands for AlertDialog, AlertDialogTitle and so on.
    const names = area.groups.flatMap((group) => group.names ?? []);
    const absent = area.groups.flatMap((group) => group.absent ?? []);
    return new Set([
      ...names.filter((name) => tree.components.some((part) => entryOf(part, names) === name)),
      ...tree.components.filter((part) => !entryOf(part, names)),
      ...absent.filter((name) => tree.components.includes(joined(name))),
    ]);
  }
  if (area.ariaGroup) return new Set(tree.ariaAttributes);
  return null;
}

/**
 * The entry a component function belongs to: the longest name it starts with.
 * A new component whose name starts like another one counts as its part.
 */
function entryOf(part, names) {
  return names
    .filter((name) => part.startsWith(joined(name)))
    .sort((a, b) => b.length - a.length)[0];
}

const covered = (area, name, shown) => area.from === 'components' && shown.has(entryOf(name, [...shown]));

/** Which group each longhand and shorthand belongs to. */
function placeProperties(area, { properties, tree }, fail) {
  const hidden = new Set(area.hidden);
  const rows = new Map(properties.properties.map((row) => [row.property, row.group]));
  for (const name of hidden) if (!rows.has(name)) fail(`${name} is hidden, but the source has no such name`);
  const shorthands = new Map(tree.shorthands.map((row) => [row.name, row.first]));
  const taken = new Map();
  for (const group of area.groups) for (const name of group.also ?? []) taken.set(name, group);
  const placed = new Map(area.groups.map((group) => [group, []]));
  const names = new Set([...rows.keys(), ...shorthands.keys(), ...tree.spelled, ...taken.keys()]);
  const groupOf = (name) => {
    if (taken.has(name)) return taken.get(name);
    if (rows.has(name)) return area.groups.find((group) => Array.isArray(group.from) && group.from.includes(rows.get(name)));
    const first = shorthands.get(name);
    return first && first !== name ? groupOf(first) : undefined;
  };
  for (const name of names) {
    if (hidden.has(name)) continue;
    const group = groupOf(name);
    if (group) placed.get(group).push(name);
  }
  return placed;
}

/** `<tag>`, `:state` and `::part` entries that are typed against the source. */
function checkSelectorsAndTags(area, items, tree, fail) {
  const compare = (pattern, list, ignore = []) => {
    const found = new Map(items.flatMap((item) => (pattern.test(item.name) ? [[pattern.exec(item.name)[1], item]] : [])));
    for (const [name, item] of found) {
      if (list.includes(name) && item.state === 'notYet') fail(`${item.name} is "not yet", but the source has it`);
      if (!list.includes(name) && item.state !== 'notYet') fail(`${item.name} works, but the source has no such name`);
    }
    for (const name of list) if (!found.has(name) && !ignore.includes(name)) fail(`${name} is in the source, but not on the page`);
  };
  if (area.tags) compare(/^<([a-zA-Z]+)>$/, tree[area.tags]);
  if (area.id === 'selectors') {
    compare(/^:([a-z-]+)(?:\(\))?$/, tree.pseudoClasses, ['-webkit-any-link', '-webkit-autofill']);
    compare(/^::([a-z-]+)(?:\(\))?$/, tree.pseudoElements);
  }
}
