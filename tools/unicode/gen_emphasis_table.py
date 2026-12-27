#!/usr/bin/env python3
"""Generate the no-mark range table for `crates/div-text/src/emphasis.rs`.

Inputs (Unicode 16.0.0, https://www.unicode.org/Public/16.0.0/ucd/):
  UnicodeData.txt  general category, decomposition
  PropList.txt     White_Space (checked to be inside the table, not used to build it)

Rule (see the doc comments in emphasis.rs):
  no mark  <=>  gc in {Zs, Zl, Zp}                      (CSS Text Decor 3 §3.1 / 4 §3.5 `spaces`)
             or gc in {Cc, Cf, Cn} (and Cs, never a char) (CSS Text Decor 3 §3.1, 4 §3.5)
             or gc in P* and NFKD(c) is not one of the
                listed symbols                           (CSS Text Decor 3 §3.1, 4 §3.5 `punctuation`)
             or gc == Mn                                 (inferred from the Chrome 147 measurements:
                                                          a nonspacing mark after its base never adds a mark)

Usage: python tools/unicode/gen_emphasis_table.py UCD_DIR [--rust]
UCD_DIR holds the two files saved as www.unicode.org_Public_16.0.0_ucd_UnicodeData.txt and
www.unicode.org_Public_16.0.0_ucd_PropList.txt.
Prints the merged inclusive ranges as Rust source with --rust, else a summary
with the number of scalar values that get a mark.
"""

import sys
from pathlib import Path

SYMBOLS = {0x23, 0x25, 0x2030, 0x2031, 0x66A, 0x609, 0x60A, 0x26, 0x204A, 0x40, 0xA7, 0xB6, 0x204B,
           0x2053, 0x303D}
MAX = 0x10FFFF


def load(spec: Path):
    gc = ["Cn"] * (MAX + 1)
    decomp = {}
    first = None
    for line in (spec / "www.unicode.org_Public_16.0.0_ucd_UnicodeData.txt").read_text("utf-8").splitlines():
        if not line:
            continue
        f = line.split(";")
        cp = int(f[0], 16)
        name = f[1]
        if name.endswith(", First>"):
            first = cp
            continue
        lo = first if name.endswith(", Last>") else cp
        first = None
        for c in range(lo, cp + 1):
            gc[c] = f[2]
        if f[5]:
            parts = f[5].split()
            if parts[0].startswith("<"):
                parts = parts[1:]
            decomp[cp] = [int(p, 16) for p in parts]
    white = set()
    for line in (spec / "www.unicode.org_Public_16.0.0_ucd_PropList.txt").read_text("utf-8").splitlines():
        line = line.split("#")[0].strip()
        if not line:
            continue
        rng, prop = [x.strip() for x in line.split(";")]
        if prop != "White_Space":
            continue
        a, _, b = rng.partition("..")
        white.update(range(int(a, 16), int(b or a, 16) + 1))
    return gc, decomp, white


def nfkd(cp, decomp):
    if cp not in decomp:
        return [cp]
    out = []
    for c in decomp[cp]:
        out += nfkd(c, decomp)
    return out


def no_mark(cp, gc, decomp):
    g = gc[cp]
    if g in ("Zs", "Zl", "Zp", "Cc", "Cf", "Cn", "Cs"):
        return True
    if g[0] == "P":
        d = nfkd(cp, decomp)
        return not (len(d) == 1 and d[0] in SYMBOLS)
    return g == "Mn"


def main():
    spec = Path(sys.argv[1])
    gc, decomp, white = load(spec)
    flags = [no_mark(c, gc, decomp) for c in range(MAX + 1)]
    assert all(flags[c] for c in white), "a White_Space character would get a mark"
    ranges = []
    c = 0
    while c <= MAX:
        if flags[c]:
            s = c
            while c + 1 <= MAX and flags[c + 1]:
                c += 1
            ranges.append((s, c))
        c += 1
    symbols_p = sorted(c for c in range(MAX + 1) if gc[c][0] == "P" and not flags[c])
    if "--rust" in sys.argv:
        for a, b in ranges:
            print(f"    (0x{a:04X}, 0x{b:04X}),")
    else:
        print("ranges", len(ranges))
        print("P* symbols kept:", " ".join(f"U+{c:04X}" for c in symbols_p))
        marked = sum(1 for c in range(MAX + 1) if gc[c] != "Cs" and not flags[c])
        print("scalar values with a mark:", marked)


if __name__ == "__main__":
    main()
