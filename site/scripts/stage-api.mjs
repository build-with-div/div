// Copy only after Astro and Pagefind have finished. Rustdoc has its own search.
import { cpSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';

const source = process.env.DIV_RUSTDOC;
if (source) {
  const page = readFileSync('dist/reference/rust/index.html', 'utf8');
  for (const name of ['div', 'div_components', 'div_macros']) {
    if (!page.includes(`href="/api/${name}/"`) ||
        !statSync(join(source, name, 'index.html')).isFile())
      throw new Error(`Incomplete Rust API reference for ${name}`);
  }
  for (const folder of ['static.files', 'src', 'search.index']) {
    if (!statSync(join(source, folder)).isDirectory())
      throw new Error(`Missing rustdoc directory ${folder}`);
  }
  cpSync(source, 'dist/api', { recursive: true, force: false, errorOnExist: true });
}
