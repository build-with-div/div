// Each version is staged only when every native target has both artifacts.
import { version } from './project.mjs';

export const targets = [
  ['x86_64-pc-windows-msvc', 'Windows', 'x64', 'zip'],
  ['aarch64-pc-windows-msvc', 'Windows', 'ARM64', 'zip'],
  ['x86_64-unknown-linux-gnu', 'Linux', 'x64', 'tar.gz'],
  ['aarch64-unknown-linux-gnu', 'Linux', 'ARM64', 'tar.gz'],
  ['aarch64-apple-darwin', 'macOS', 'Apple Silicon', 'zip'],
];

export function downloads(records) {
  if (!Array.isArray(records)) throw new Error('Expected a list of release files');
  if (!records.length) return [];
  if (records.length !== targets.length) throw new Error('Missing or duplicate platforms');
  const files = new Set();
  return targets.map(([target, system, cpu, extension]) => {
    const row = records.find((item) => item.target === target);
    if (!row || row.cli?.name !== `div-${version}-${target}.${extension}` ||
        !new RegExp(`^skia-binaries-[a-f0-9]{20}-${target}-[a-z0-9_-]+\\.tar\\.gz$`).test(row.skia?.name))
      throw new Error(`Missing or invalid artifacts for ${target}`);
    for (const { name, bytes, sha256 } of [row.cli, row.skia]) {
      if (!Number.isSafeInteger(bytes) || bytes <= 0 || bytes > 100_000_000 ||
          !/^[0-9a-f]{64}$/.test(sha256) || files.has(name))
        throw new Error(`Invalid size, digest or duplicate file for ${name}`);
      files.add(name);
    }
    return { ...row, system, cpu, extension };
  });
}
