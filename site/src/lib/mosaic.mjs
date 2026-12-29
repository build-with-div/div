// The squares of the feature list as one small SVG: a run of squares with the
// same sign is one dashed line, so the whole list takes a few kB and a handful
// of elements, not one element for each feature.

export const pitch = 11;
export const size = 9;

/**
 * @param {string[]} signs  one of `w`, `p`, `b` and `n` for each square
 * @param {number} columns
 */
export function mosaic(signs, columns) {
  /** Dashed lines through the middle of the squares, one for each run. */
  const lines = { w: '', p: '', b: '', n: '' };
  /** The inside of the squares that have an outline. */
  let inside = '';
  /** The upper left half of "partly" and the dot of "in progress". */
  let halves = '';
  let dots = '';
  for (let at = 0; at < signs.length; ) {
    const sign = signs[at];
    if (!(sign in lines)) throw new Error(`no sign "${sign}"`);
    const column = at % columns;
    let length = 1;
    while (column + length < columns && signs[at + length] === sign) length++;
    const [x, y] = [column * pitch, Math.floor(at / columns) * pitch];
    const middle = y + size / 2;
    lines[sign] += `M${x} ${middle}h${length * pitch - (pitch - size)}`;
    if (sign !== 'w') inside += `M${x + 1} ${middle}h${length * pitch - (pitch - size) - 2}`;
    for (let square = 0; square < length; square++) {
      const left = x + square * pitch;
      if (sign === 'p') halves += `M${left} ${y}h${size}l-${size} ${size}z`;
      if (sign === 'b') dots += `M${left + size / 2} ${middle}h0`;
    }
    at += length;
  }
  const gap = pitch - size;
  return {
    width: columns * pitch - gap,
    height: Math.ceil(signs.length / columns) * pitch - gap,
    lines,
    inside,
    halves,
    dots,
  };
}
