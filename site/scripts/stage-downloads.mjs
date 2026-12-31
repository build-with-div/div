// Verify all files before copying any into the static site.
import { createHash } from 'node:crypto';
import { copyFileSync, lstatSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { downloads } from '../src/lib/downloads.mjs';
import { version } from '../src/lib/project.mjs';

export function stage(records, source, dest) {
  const files = downloads(records).flatMap(({ cli, skia }) => [cli, skia]);
  if (!files.length) return;
  for (const file of files) {
    const path = join(source, file.name);
    const info = lstatSync(path);
    if (!info.isFile() || info.size !== file.bytes ||
        createHash('sha256').update(readFileSync(path)).digest('hex') !== file.sha256)
      throw new Error(`Release file differs from its reviewed manifest: ${file.name}`);
  }
  const folder = join(dest, version);
  mkdirSync(folder, { recursive: true });
  for (const file of files) {
    copyFileSync(join(source, file.name), join(folder, file.name));
    writeFileSync(join(folder, file.name + '.sha256'), `${file.sha256}  ${file.name}\n`);
  }
  writeFileSync(join(folder, 'SHA256SUMS'), files.map(f => `${f.sha256}  ${f.name}\n`).join(''));
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  const records = JSON.parse(readFileSync(new URL('../src/data/downloads.json', import.meta.url)));
  stage(records, process.argv[2], fileURLToPath(new URL('../dist/downloads/', import.meta.url)));
}
