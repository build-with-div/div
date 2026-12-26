// The longhands of div-style against src/data/properties.json. The table
// needs Rust to be written again (site/tools/style-table), but its names can
// be compared with the source without it.

/** The CSS names in generated_properties.rs, without the ones it lists as internal. */
export function propertyNames(source) {
  const names = [...source.matchAll(/^\s*css_name: "([^"]+)",/gm)].map((match) => match[1]);
  const list = /pub const INTERNAL_CSS_NAMES: &\[&str\] = &\[([^\]]*)\];/.exec(source)?.[1];
  if (!names.length || list === undefined) throw new Error('found no property names: the source changed, repair property-names.mjs');
  const internal = new Set([...list.matchAll(/"([^"]+)"/g)].map((match) => match[1]));
  return [...new Set(names)].filter((name) => !internal.has(name));
}

/** What is wrong with the table's names, one line for each. */
export function nameErrors(source, table) {
  const inSource = new Set(propertyNames(source));
  const inTable = new Set(table.properties.map((row) => row.property));
  return [
    ...[...inSource].filter((name) => !inTable.has(name)).map((name) => `${name} is in div-style, but not in the table`),
    ...[...inTable].filter((name) => !inSource.has(name)).map((name) => `${name} is in the table, but not in div-style`),
  ];
}
