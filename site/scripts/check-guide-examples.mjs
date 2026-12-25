// Verify the Rust files displayed by the guides are the files compiled by the
// integration test. The site reads the source directly rather than copying it.
import { readFileSync, readdirSync } from 'node:fs';

const root = new URL('../../', import.meta.url);
const docs = new URL('site/src/content/docs/docs/', root);
const read = (path, base = root) => readFileSync(new URL(path, base), 'utf8');
const pages = ['cookbook.mdx', 'tutorial.mdx', ...readdirSync(new URL('guides/', docs))
  .filter((file) => file.endsWith('.mdx')).map((file) => `guides/${file}`)];
const compiled = new Set(Array.from(read('crates/divui/tests/guides.rs')
  .matchAll(/= "\.\.\/\.\.\/\.\.\/examples\/guides\/([\w/]+)\.rs",/g), ([, name]) => name));
const displayed = new Set();
for (const page of pages) {
  for (const [, name] of read(page, docs).matchAll(/<Guide name="([\w/]+)"\s*\/>/g)) {
    if (!compiled.has(name)) throw new Error(`${page}: ${name} is not compiled by guides.rs`);
    if (displayed.has(name)) throw new Error(`${page}: duplicate guide example ${name}`);
    read(`examples/guides/${name}.rs`);
    displayed.add(name);
  }
}
for (const name of compiled) {
  if (!displayed.has(name)) throw new Error(`guides.rs: ${name} is not displayed`);
}
console.log(`${displayed.size} guide and cookbook examples are displayed and compiled from the same files`);
