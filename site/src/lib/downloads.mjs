// Publish the optional Skia set only when every native host has a verified archive.
export const targets = [
  ['x86_64-pc-windows-msvc', 'Windows', 'x64'],
  ['aarch64-pc-windows-msvc', 'Windows', 'ARM64'],
  ['x86_64-unknown-linux-gnu', 'Linux', 'x64'],
  ['aarch64-unknown-linux-gnu', 'Linux', 'ARM64'],
  ['aarch64-apple-darwin', 'macOS', 'Apple Silicon'],
];

export function downloads(records) {
  if (!Array.isArray(records)) throw new Error('Expected a list of release files');
  if (!records.length) return [];
  if (records.length !== targets.length) throw new Error('Missing or duplicate platforms');
  let revision, release;
  return targets.map(([target, system, cpu]) => {
    const row = records.find((item) => item.target === target);
    const match = new RegExp(`^skia-binaries-([a-f0-9]{20})-${target}-[a-z0-9_-]+\\.tar\\.gz$`).exec(row?.skia?.name);
    if (!match || 'cli' in row || (revision && revision !== match[1]))
      throw new Error(`Missing or invalid Skia archive for ${target}`);
    revision = match[1];
    const { bytes, sha256, url, name } = row.skia;
    const prefix = 'https://github.com/build-with-div/div/releases/download/';
    const tag = typeof url === 'string' && url.startsWith(prefix) && url.slice(prefix.length).split('/')[0];
    if (!tag || !/^skia-\d+\.\d+\.\d+-[1-9]\d*$/.test(tag) ||
        url !== prefix + tag + '/' + name || (release && release !== tag))
      throw new Error(`Missing or invalid GitHub release for ${target}`);
    release = tag;
    if (!Number.isSafeInteger(bytes) || bytes <= 0 || bytes > 100_000_000 ||
        typeof sha256 !== 'string' || !/^[0-9a-f]{64}$/.test(sha256))
      throw new Error(`Invalid size or digest for ${target}`);
    return { target, system, cpu, skia: row.skia };
  });
}
