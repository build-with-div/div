// Generate two files from the Rust source, so that the site lists exactly
// what main supports: src/data/elements.json, the element table of the
// Elements reference, and src/data/tree.json, the other names that the page
// /features/ has to list (shorthands, components, SVG elements, selectors and
// ARIA attributes).
//
//   node scripts/gen-reference.mjs           # write both files
//   node scripts/gen-reference.mjs --check   # fail if one is out of date
//
// It reads, from the repository:
//   crates/divui/src/element.rs               tag_definition: the tags
//   crates/div-engine/src/lib.rs            create_native_element: default display
//   crates/div-engine/src/accessibility.rs  named_role, inferred_role: default role
//   crates/div-engine/src/interaction.rs    control and input types
//   crates/div-style/src/shorthand.rs       shorthands and their longhands
//   crates/div-style/src/generated_properties.rs   the longhands' CSS names
//   crates/div-style/src/selector.rs, selector_parser.rs   pseudo-elements and -classes
//   crates/div-components/src/*.rs          the #[component] functions
//   crates/div-paint/src/svg/               the SVG elements the painter names
//   crates/div-engine/src/*.rs              the aria- attributes
//
// The style properties table (src/data/properties.json) needs Rust: it is
// written by site/tools/style-table (see site/README.md). This script only
// compares its names with generated_properties.rs, and fails in both modes
// when one is missing or left over.
import { readFileSync, readdirSync, writeFileSync, mkdirSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { nameErrors } from './property-names.mjs';
import { parseTagTable } from './tag-table.mjs';

const site = join(dirname(fileURLToPath(import.meta.url)), '..');
const repo = join(site, '..');
const read = (path) => readFileSync(join(repo, path), 'utf8').replace(/\r\n/g, '\n');

/** The body of `fn name(` up to the matching closing brace. */
function functionBody(source, signature) {
  const start = source.indexOf(signature);
  if (start < 0) throw new Error(`cannot find ${signature}`);
  let depth = 0;
  for (let i = source.indexOf('{', start); i < source.length; i++) {
    if (source[i] === '{') depth++;
    else if (source[i] === '}' && --depth === 0) return source.slice(start, i + 1);
  }
  throw new Error(`unterminated ${signature}`);
}

function elements() {
  const rows = parseTagTable(functionBody(read('crates/divui/src/element.rs'), 'fn tag_definition('));

  const engine = read('crates/div-engine/src/lib.rs');
  const ctor = functionBody(engine, 'pub fn create_native_element(');
  const display = {};
  for (const m of ctor.matchAll(/((?:\s*\|?\s*ElementTag::\w+)+)\s*=>\s*Display::(\w+)/g)) {
    for (const k of m[1].matchAll(/ElementTag::(\w+)/g)) display[k[1]] = m[2];
  }

  const a11y = read('crates/div-engine/src/accessibility.rs');
  const roleFn = functionBody(a11y, 'fn inferred_role(');
  const tagMatch = roleFn.slice(roleFn.indexOf('match tag {'));
  const role = {};
  for (const m of tagMatch.matchAll(/((?:\s*\|?\s*ElementTag::\w+)+)\s*=>\s*Role::(\w+)/g)) {
    for (const k of m[1].matchAll(/ElementTag::(\w+)/g)) role[k[1]] = m[2];
  }
  const fallback = /_\s*=>\s*Role::(\w+)/.exec(tagMatch)?.[1];
  // Form controls take their role from their control type instead.
  const controlRole = {};
  const controlMatch = roleFn.slice(roleFn.indexOf('match control {'), roleFn.indexOf('match tag {'));
  for (const m of controlMatch.matchAll(/FormControlRole::(\w+)\s*=>\s*Role::(\w+)/g)) controlRole[m[1]] = m[2];
  // An element the engine knows by its local name has that name's role.
  const namedRole = {};
  for (const m of functionBody(a11y, 'fn named_role(').matchAll(/"([a-z0-9]+)"\s*=>\s*Some\(Role::(\w+)\)/g)) {
    namedRole[m[1]] = m[2];
  }

  const interaction = read('crates/div-engine/src/interaction.rs');
  const forTag = functionBody(interaction, 'pub(crate) fn for_tag(');
  const control = {};
  for (const m of forTag.matchAll(/ElementTag::(\w+)\s*=>\s*FormControlRole::(\w+)/g)) control[m[1]] = m[2];
  // input's role follows its `type` attribute.
  const typeArm = interaction.slice(interaction.indexOf('"type" if is_input'));
  const typeMatch = typeArm.slice(0, typeArm.indexOf('};'));
  const inputTypes = [];
  for (const m of typeMatch.matchAll(/((?:\s*\|?\s*"[a-z]+")+)\s*=>\s*FormControlRole::(\w+)/g)) {
    for (const t of m[1].matchAll(/"([a-z]+)"/g)) inputTypes.push({ type: t[1], role: controlRole[m[2]] });
  }
  const other = /_\s*=>\s*FormControlRole::(\w+)/.exec(typeMatch)?.[1];
  inputTypes.push({ type: '(any other, or none)', role: controlRole[other] });

  const kebab = (s) => s.replace(/([a-z])([A-Z])/g, '$1-$2').toLowerCase();
  return {
    elements: rows.map((row) => ({
      tag: row.tag,
      kind: row.kind,
      display: kebab(row.displayOverride ?? display[row.kind] ?? 'unknown'),
      control: control[row.kind] !== undefined,
      role: namedRole[row.tag] ?? (control[row.kind] ? controlRole[control[row.kind]] : (role[row.kind] ?? fallback)),
    })),
    inputTypes,
  };
}

/** The names that /features/ lists beside the elements and the longhands. */
function tree() {
  const some = (name, list) => {
    if (!list.length) throw new Error(`found no ${name}: the source changed, repair gen-reference.mjs`);
    return list;
  };
  const files = (dir) =>
    readdirSync(join(repo, dir), { withFileTypes: true, recursive: true })
      .filter((entry) => entry.isFile() && entry.name.endsWith('.rs') && !entry.name.includes('tests'))
      .map((entry) => join(entry.parentPath, entry.name).slice(repo.length + 1))
      .sort();

  // shorthands! { Margin "margin" literals_box::sides => [MarginTop, …]; }
  const generated = read('crates/div-style/src/generated_properties.rs');
  const cssName = {};
  for (const m of generated.matchAll(/property: StyleProperty::(\w+),\s+css_name: "([^"]+)"/g)) cssName[m[1]] ??= m[2];
  const shorthand = read('crates/div-style/src/shorthand.rs');
  const table = shorthand.slice(shorthand.indexOf('\nshorthands! {'));
  const shorthands = [];
  for (const m of table.slice(0, table.indexOf('\n}')).matchAll(/^    \w+ "([\w-]+)" [^;[]*\[\s*(\w+)/gm)) {
    if (!cssName[m[2]]) throw new Error(`${m[1]}: no CSS name for ${m[2]}`);
    shorthands.push({ name: m[1], first: cssName[m[2]] });
  }
  if (functionBody(shorthand, 'pub fn expand(name: &str').includes('name == "all"')) shorthands.push({ name: 'all', first: null });
  // Longhands whose name in a style sheet isn't the schema's.
  const spelled = [...functionBody(shorthand, 'pub fn longhand(').matchAll(/"([\w-]+)" => Some/g)].map((m) => m[1]);

  const components = files('crates/div-components/src')
    .flatMap((file) => [...read(file).matchAll(/#\[component[^\]]*\](?:\s*#\[[^\]]*\])*\s*pub fn (\w+)/g)])
    .map((m) => m[1])
    .sort();

  // An element the painter does not name draws nothing, as `defs` should.
  const svg = files('crates/div-paint/src/svg').filter((file) => !file.endsWith('attributes.rs')).map(read).join('\n');
  const svgNames =
    'a animate animateMotion animateTransform circle clipPath desc ellipse filter foreignObject g image line linearGradient marker mask path pattern polygon polyline radialGradient rect set stop svg switch symbol text textPath tspan use view'.split(' ');
  const svgElements = svgNames.filter((name) => svg.includes(`"${name}"`));
  if (/_ => Kind::Nothing/.test(svg)) svgElements.push('defs');

  const parser = read('crates/div-style/src/selector_parser.rs');
  const pseudoClasses = new Set();
  for (const m of functionBody(parser, 'fn pseudo(&mut self)').matchAll(/((?:"[\w-]+"\s*\|?\s*)+)=>/g)) {
    for (const name of m[1].matchAll(/"([\w-]+)"/g)) pseudoClasses.add(name[1]);
  }
  const names = /const NAMES: [^=]*= \[([\s\S]*?)\];/.exec(read('crates/div-style/src/selector.rs'))?.[1] ?? '';
  const pseudoElements = [...names.matchAll(/\("([\w-]+)"/g)].map((m) => m[1]);

  const aria = new Set(
    files('crates/div-engine/src').flatMap((file) => [...read(file).matchAll(/"(aria-[a-z]+)"/g)].map((m) => m[1])),
  );
  return {
    shorthands: some('shorthands', shorthands),
    spelled: some('spelled names', spelled),
    components: some('components', components),
    svgElements: some('SVG elements', svgElements.sort()),
    pseudoClasses: some('pseudo-classes', [...pseudoClasses].sort()),
    pseudoElements: some('pseudo-elements', pseudoElements.sort()),
    ariaAttributes: some('ARIA attributes', [...aria].sort()),
  };
}

const outputs = {
  'src/data/elements.json': elements(),
  'src/data/tree.json': tree(),
};

const check = process.argv.includes('--check');
let stale = false;
for (const [path, data] of Object.entries(outputs)) {
  const text = JSON.stringify(data, null, 2) + '\n';
  const file = join(site, path);
  let current = '';
  try {
    current = readFileSync(file, 'utf8').replace(/\r\n/g, '\n');
  } catch {}
  if (current === text) continue;
  if (check) {
    console.error(`${path} is out of date: run node scripts/gen-reference.mjs`);
    stale = true;
  } else {
    mkdirSync(dirname(file), { recursive: true });
    writeFileSync(file, text);
    console.log(`wrote ${path}`);
  }
}
const names = nameErrors(
  read('crates/div-style/src/generated_properties.rs'),
  JSON.parse(readFileSync(join(site, 'src/data/properties.json'), 'utf8')),
);
if (names.length) {
  console.error(`src/data/properties.json is out of date: run site/tools/style-table (site/README.md)\n${names.join('\n')}`);
  stale = true;
}
if (stale) process.exit(1);
