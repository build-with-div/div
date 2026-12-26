#!/usr/bin/env python3
"""Generate the data tables of `crates/div-text/src/transform.rs` (the `text-transform` property).

Usage: python tools/unicode/gen_transform_tables.py UCD_DIR [--check TRANSFORM_RS]

UCD_DIR is a directory with these Unicode 16.0.0 Character Database files, under their own names
(`UnicodeData.txt`) or with the prefix `www.unicode.org_Public_16.0.0_ucd_` that a saved copy of
https://www.unicode.org/Public/16.0.0/ucd/ may carry. They are read, never downloaded, and are not part
of the repository:

    UnicodeData.txt            simple case mappings (fields 12, 13, 14), general category (field 2),
                               canonical combining class (field 3), decompositions (field 5), names
    SpecialCasing.txt          unconditional full uppercase mappings
    DerivedCoreProperties.txt  Cased, Case_Ignorable, Grapheme_Extend
    PropList.txt               Soft_Dotted, Prepended_Concatenation_Mark
    DerivedAge.txt             which code points have an age in Unicode 16.0

Two tables come from specifications and are written below as literals, with their sections cited:
CSS Text Module Level 4, Appendix G (Small Kana Mappings) and MathML Core, Appendix C.1 (italic mappings).

The tables and their rules:

    UPPERCASE_RUNS, LOWERCASE_RUNS  simple case mappings as (first, last, stride, delta) runs: every stride-th
                                    code point from first to last maps to itself + delta, no other code point in
                                    the range has a mapping; checked for all code points U+0000 to U+10FFFF
    TITLECASE_EXCEPTIONS            code points whose simple titlecase differs from the simple uppercase
    SPECIAL_UPPERCASE               unconditional SpecialCasing.txt uppercase mappings that differ from the simple
                                    one (the script also checks that U+0130 is the only such lowercase mapping)
    CASED, CASE_IGNORABLE           DerivedCoreProperties.txt properties as ranges
    WORD_BREAK_IGNORED              UAX #29 (revision 45) Table 3 Word_Break Extend, Format and ZWJ, the classes
                                    rule WB4 ignores: Grapheme_Extend or Mc or Emoji_Modifier (U+1F3FB..U+1F3FF,
                                    checked by name), Cf except U+200B, U+200C and Prepended_Concatenation_Mark,
                                    and U+200D
    SOFT_DOTTED                     PropList.txt property as ranges
    COMBINING_CLASSES               nonzero canonical combining classes as (first, last, class is 230) ranges
    GREEK_LETTERS                   Greek letters (U+0370..U+03FF, U+1F00..U+1FFF) whose full canonical
                                    decomposition starts with a letter, with flags for accent, dialytika and
                                    ypogegrammeni; a singleton decomposition counts only if it gives Ll or Lu
    FULL_WIDTH_RUNS                 <wide> decompositions mapped back, <narrow> decompositions mapped forward
    SMALL_KANA, MATH_ITALIC_RUNS    the specification literals below
    UNICODE_16_ASSIGNED             DerivedAge.txt code points as toggle points [first, last + 1, ...]

Without --check, the script prints the tables as Rust source. With --check TRANSFORM_RS, it compares each
generated table (doc comment, attribute and constant) with the one in that file, character for character,
prints the tables that differ or are missing, and exits with 1 if any does, 0 if all match.
"""

import argparse
import bisect
import os
import re
import sys

UNICODE_VERSION = "16.0.0"
SAVED_PREFIX = "www.unicode.org_Public_16.0.0_ucd_"

# CSS Text Module Level 4, Appendix G, Small Kana Mappings: (small kana, full-size kana).
SMALL_KANA = [
    (0x3041, 0x3042), (0x3043, 0x3044), (0x3045, 0x3046), (0x3047, 0x3048), (0x3049, 0x304A),
    (0x3063, 0x3064), (0x3083, 0x3084), (0x3085, 0x3086), (0x3087, 0x3088), (0x308E, 0x308F),
    (0x3095, 0x304B), (0x3096, 0x3051), (0x30A1, 0x30A2), (0x30A3, 0x30A4), (0x30A5, 0x30A6),
    (0x30A7, 0x30A8), (0x30A9, 0x30AA), (0x30C3, 0x30C4), (0x30E3, 0x30E4), (0x30E5, 0x30E6),
    (0x30E7, 0x30E8), (0x30EE, 0x30EF), (0x30F5, 0x30AB), (0x30F6, 0x30B1), (0x31F0, 0x30AF),
    (0x31F1, 0x30B7), (0x31F2, 0x30B9), (0x31F3, 0x30C8), (0x31F4, 0x30CC), (0x31F5, 0x30CF),
    (0x31F6, 0x30D2), (0x31F7, 0x30D5), (0x31F8, 0x30D8), (0x31F9, 0x30DB), (0x31FA, 0x30E0),
    (0x31FB, 0x30E9), (0x31FC, 0x30EA), (0x31FD, 0x30EB), (0x31FE, 0x30EC), (0x31FF, 0x30ED),
    (0xFF67, 0xFF71), (0xFF68, 0xFF72), (0xFF69, 0xFF73), (0xFF6A, 0xFF74), (0xFF6B, 0xFF75),
    (0xFF6C, 0xFF94), (0xFF6D, 0xFF95), (0xFF6E, 0xFF96), (0xFF6F, 0xFF82), (0x1B132, 0x3053),
    (0x1B150, 0x3090), (0x1B151, 0x3091), (0x1B152, 0x3092), (0x1B155, 0x30B3), (0x1B164, 0x30F0),
    (0x1B165, 0x30F1), (0x1B166, 0x30F2), (0x1B167, 0x30F3),
]

# MathML Core, Appendix C.1, italic mappings (112 rows), as (first original, last original, first italic) runs of
# consecutive originals with consecutive italic forms.
MATH_ITALIC_RUNS = [
    (0x0041, 0x005A, 0x1D434), (0x0061, 0x0067, 0x1D44E), (0x0068, 0x0068, 0x210E), (0x0069, 0x007A, 0x1D456),
    (0x0131, 0x0131, 0x1D6A4), (0x0237, 0x0237, 0x1D6A5), (0x0391, 0x03A1, 0x1D6E2), (0x03A3, 0x03A9, 0x1D6F4),
    (0x03B1, 0x03C9, 0x1D6FC), (0x03D1, 0x03D1, 0x1D717), (0x03D5, 0x03D5, 0x1D719), (0x03D6, 0x03D6, 0x1D71B),
    (0x03F0, 0x03F0, 0x1D718), (0x03F1, 0x03F1, 0x1D71A), (0x03F4, 0x03F4, 0x1D6F3), (0x03F5, 0x03F5, 0x1D716),
    (0x2202, 0x2202, 0x1D715), (0x2207, 0x2207, 0x1D6FB),
]

# Flags of GREEK_LETTERS: 1 accent (varia, oxia or tonos, perispomeni), 2 dialytika, 4 ypogegrammeni. Breathings,
# the vrachy and the macron need no flag.
GREEK_MARK_FLAGS = {0x300: 1, 0x301: 1, 0x342: 1, 0x308: 2, 0x345: 4, 0x313: 0, 0x314: 0, 0x306: 0, 0x304: 0}

DOCS = {
    "UPPERCASE_RUNS": "Simple uppercase mappings, `UnicodeData.txt` 16.0 field 12, as `(first, last, stride, delta)` runs\n"
    "(see [`case_run_mapping`]).",
    "LOWERCASE_RUNS": "Simple lowercase mappings, `UnicodeData.txt` 16.0 field 13, as `(first, last, stride, delta)` runs\n"
    "(see [`case_run_mapping`]).",
    "TITLECASE_EXCEPTIONS": "Code points whose simple titlecase mapping (`UnicodeData.txt` 16.0 field 14) differs from "
    "the simple\nuppercase one, as `(first, last, titlecase)`; `None` means the character is its own titlecase.",
    "SPECIAL_UPPERCASE": "Unconditional full uppercase mappings of `SpecialCasing.txt` 16.0 that differ from the simple "
    "ones,\nsorted by code point.",
    "CASED": "The `Cased` property, `DerivedCoreProperties.txt` 16.0, as inclusive ranges.",
    "CASE_IGNORABLE": "The `Case_Ignorable` property, `DerivedCoreProperties.txt` 16.0, as inclusive ranges.",
    "WORD_BREAK_IGNORED": "The characters UAX #29 (revision 45) rule WB4 passes over, Word_Break Extend, Format and "
    "ZWJ, as\ninclusive ranges. Derived as Table 3 defines them from `DerivedCoreProperties.txt` 16.0 "
    "(Grapheme_Extend),\n`UnicodeData.txt` 16.0 (Mc, Cf, and the names of the Emoji_Modifier characters U+1F3FB to "
    "U+1F3FF) and\n`PropList.txt` 16.0 (Prepended_Concatenation_Mark).",
    "SOFT_DOTTED": "The `Soft_Dotted` property, `PropList.txt` 16.0, as inclusive ranges.",
    "COMBINING_CLASSES": "Code points with a nonzero canonical combining class, `UnicodeData.txt` 16.0 field 3, as\n"
    "`(first, last, class is 230)` ranges.",
    "GREEK_LETTERS": "Greek letters (U+0370 to U+03FF, U+1F00 to U+1FFF) with a canonical decomposition in "
    "`UnicodeData.txt` 16.0\nthat starts with a letter, as `(letter, base letter, flags)`; the flags are "
    "[`GREEK_ACCENT`], [`GREEK_DIALYTIKA`] and\n[`GREEK_YPOGEGRAMMENI`]. The one singleton is U+1FBE GREEK "
    "PROSGEGRAMMENI, which decomposes to `ι`.",
    "FULL_WIDTH_RUNS": "Full-width forms from the `<wide>` and `<narrow>` decompositions of `UnicodeData.txt` 16.0 "
    "(CSS Text 3,\n§2.1.1), as `(first, last, first full-width form)` runs.",
    "SMALL_KANA": "CSS Text 3 and 4, Appendix G (Small Kana Mappings), as `(small kana, full-size kana)` sorted by the "
    "small kana.",
    "MATH_ITALIC_RUNS": "MathML Core, C.1 italic mappings, as `(first, last, first italic character)` runs.",
    "UNICODE_16_ASSIGNED": "The code points that have an age in `DerivedAge.txt` 16.0 (assigned characters, private "
    "use, surrogates,\nnoncharacters), as toggle points: ranges `[first, last + 1)` one after another.",
}


class Ucd:
    """The Unicode 16.0 data files in one directory."""

    def __init__(self, directory):
        self.directory = directory
        self.fields = {}
        for code, fields in self._unicode_data():
            self.fields[code] = fields

    def path(self, name):
        for candidate in (name, SAVED_PREFIX + name):
            full = os.path.join(self.directory, candidate)
            if os.path.isfile(full):
                return full
        sys.exit(f"{name} not found in {self.directory}")

    def lines(self, name):
        """The data lines of a UCD file, comments removed. Files with a version header must be 16.0.0."""
        with open(self.path(name), encoding="utf-8") as file:
            text = file.read().splitlines()
        if name != "UnicodeData.txt":
            header = text[0] if text else ""
            if f"-{UNICODE_VERSION}.txt" not in header:
                sys.exit(f"{name} is not version {UNICODE_VERSION}: {header!r}")
        for line in text:
            line = line.split("#", 1)[0].strip()
            if line:
                yield [part.strip() for part in line.split(";")]

    def _unicode_data(self):
        """(code point, fields) for every code point UnicodeData.txt lists, First/Last ranges expanded."""
        first = None
        for fields in self.lines("UnicodeData.txt"):
            code = int(fields[0], 16)
            if fields[1].endswith(", First>"):
                first = code
            elif fields[1].endswith(", Last>"):
                for each in range(first, code + 1):
                    yield each, fields
            else:
                yield code, fields

    def property_set(self, name, prop):
        """The code points that have the binary property `prop` in the property file `name`."""
        out = set()
        for fields in self.lines(name):
            if fields[1] == prop:
                out.update(code_range(fields[0]))
        return out

    def category(self, code):
        return self.fields[code][2] if code in self.fields else "Cn"

    def name(self, code):
        return self.fields[code][1]


def code_range(text):
    first, _, last = text.partition("..")
    return range(int(first, 16), int(last or first, 16) + 1)


def ranges(codes):
    """Sorted inclusive [first, last] ranges of a set of code points."""
    out = []
    for code in sorted(codes):
        if out and out[-1][1] + 1 == code:
            out[-1][1] = code
        else:
            out.append([code, code])
    return out


def simple_mapping(ucd, index):
    return {code: int(fields[index], 16) for code, fields in ucd.fields.items() if fields[index]}


def case_runs(mapping):
    """(first, last, stride, delta) runs of a simple case mapping, checked for every code point."""
    runs = []
    for code in sorted(mapping):
        delta = mapping[code] - code
        if runs:
            run = runs[-1]
            if run[3] == delta and run[2] == 0 and code - run[1] in (1, 2):
                run[1], run[2] = code, code - run[1]
                continue
            if run[3] == delta and run[2] and code - run[1] == run[2]:
                run[1] = code
                continue
        runs.append([code, code, 0, delta])
    for run in runs:
        run[2] = run[2] or 1
    starts = [run[0] for run in runs]
    for code in range(0x110000):
        index = bisect.bisect_right(starts, code) - 1
        got = code
        if index >= 0:
            first, last, stride, delta = runs[index]
            if code <= last and (code - first) % stride == 0:
                got = code + delta
        if got != mapping.get(code, code):
            sys.exit(f"case runs do not reproduce U+{code:04X}")
    return runs


def special_casing(ucd):
    """(code point, lower, title, upper, condition) rows of SpecialCasing.txt."""
    rows = []
    for fields in ucd.lines("SpecialCasing.txt"):
        codes = [[int(x, 16) for x in field.split()] for field in fields[1:4]]
        condition = fields[4] if len(fields) > 4 else ""
        rows.append((int(fields[0], 16), *codes, condition))
    return rows


def full_decomposition(decompositions, code):
    if code not in decompositions:
        return [code]
    first, *rest = decompositions[code]
    return full_decomposition(decompositions, first) + [m for x in rest for m in full_decomposition(decompositions, x)]


def build(ucd):
    """Every generated table as (name, Rust element type, element strings, elements per line)."""
    upper = simple_mapping(ucd, 12)
    lower = simple_mapping(ucd, 13)
    title = simple_mapping(ucd, 14)

    def simple_upper(code):
        return upper.get(code, code)

    def simple_lower(code):
        return lower.get(code, code)

    def simple_title(code):
        return title.get(code, simple_upper(code))

    titlecase = []
    for code in sorted(set(upper) | set(title)):
        if simple_title(code) == simple_upper(code):
            continue
        target = None if simple_title(code) == code else simple_title(code)
        if titlecase and titlecase[-1][1] + 1 == code and titlecase[-1][2] == target:
            titlecase[-1][1] = code
        else:
            titlecase.append([code, code, target])

    rows = special_casing(ucd)
    special_upper = sorted((c, up) for c, lo, ti, up, cond in rows if not cond and up != [simple_upper(c)])
    special_lower = [(c, lo) for c, lo, ti, up, cond in rows if not cond and lo != [simple_lower(c)]]
    if special_lower != [(0x130, [0x69, 0x307])]:
        sys.exit(f"unexpected unconditional lowercase mappings: {special_lower}")

    extend = ucd.property_set("DerivedCoreProperties.txt", "Grapheme_Extend")
    extend |= {code for code, fields in ucd.fields.items() if fields[2] == "Mc"}
    for code in range(0x1F3FB, 0x1F400):
        if not ucd.name(code).startswith("EMOJI MODIFIER FITZPATRICK"):
            sys.exit(f"U+{code:04X} is not an Emoji_Modifier")
        extend.add(code)
    concatenation = ucd.property_set("PropList.txt", "Prepended_Concatenation_Mark")
    formats = {
        code
        for code, fields in ucd.fields.items()
        if fields[2] == "Cf" and code not in (0x200B, 0x200C) and code not in concatenation
    }
    word_break_ignored = ranges(extend | formats | {0x200D})

    classes = []
    for code in sorted(c for c, fields in ucd.fields.items() if fields[3] != "0"):
        is_230 = ucd.fields[code][3] == "230"
        if classes and classes[-1][1] + 1 == code and classes[-1][2] == is_230:
            classes[-1][1] = code
        else:
            classes.append([code, code, is_230])

    decompositions = {
        code: [int(x, 16) for x in fields[5].split()]
        for code, fields in ucd.fields.items()
        if fields[5] and not fields[5].startswith("<")
    }
    greek = []
    for code in sorted(decompositions):
        if not (0x370 <= code <= 0x3FF or 0x1F00 <= code <= 0x1FFF):
            continue
        parts = full_decomposition(decompositions, code)
        base_category = ucd.category(parts[0])
        if not base_category.startswith("L") or (len(parts) < 2 and base_category not in ("Ll", "Lu")):
            continue
        flags = 0
        for mark in parts[1:]:
            flags |= GREEK_MARK_FLAGS[mark]
        greek.append((code, parts[0], flags))

    widths = {}
    for code, fields in sorted(ucd.fields.items()):
        kind, _, target = fields[5].partition(" ")
        if kind == "<wide>":
            widths[int(target, 16)] = code
        elif kind == "<narrow>":
            widths[code] = int(target, 16)
    width_runs = []
    for code in sorted(widths):
        run = width_runs[-1] if width_runs else None
        if run and run[1] + 1 == code and run[2] + (code - run[0]) == widths[code]:
            run[1] = code
        else:
            width_runs.append([code, code, widths[code]])

    for small, full in SMALL_KANA:
        if ucd.name(small).replace("SMALL ", "") != ucd.name(full):
            sys.exit(f"U+{small:04X} and U+{full:04X} are not a small and full-size kana")

    aged = set()
    for fields in ucd.lines("DerivedAge.txt"):
        aged.update(code_range(fields[0]))
    toggles = [bound for first, last in ranges(aged) for bound in (first, last + 1)]

    def hex4(code):
        return f"0x{code:04X}"

    def char(code):
        return "'\\u{%X}'" % code

    def rust_str(codes):
        text = "".join(
            chr(c) if 0x20 < c < 0x7F and chr(c) not in '"\\' else "\\u{%X}" % c for c in codes
        )
        return f'"{text}"'

    def pairs(items):
        return [f"({hex4(a)}, {hex4(b)})" for a, b in items]

    return [
        ("UPPERCASE_RUNS", "(u32, u32, u32, i32)",
         [f"({hex4(a)}, {hex4(b)}, {s}, {d})" for a, b, s, d in case_runs(upper)], 3),
        ("LOWERCASE_RUNS", "(u32, u32, u32, i32)",
         [f"({hex4(a)}, {hex4(b)}, {s}, {d})" for a, b, s, d in case_runs(lower)], 3),
        ("TITLECASE_EXCEPTIONS", "(u32, u32, Option<char>)",
         [f"({hex4(a)}, {hex4(b)}, {'None' if t is None else 'Some(' + char(t) + ')'})" for a, b, t in titlecase], 3),
        ("SPECIAL_UPPERCASE", "(u32, &str)", [f"({hex4(c)}, {rust_str(m)})" for c, m in special_upper], 3),
        ("CASED", "(u32, u32)", pairs(ranges(ucd.property_set("DerivedCoreProperties.txt", "Cased"))), 5),
        ("CASE_IGNORABLE", "(u32, u32)",
         pairs(ranges(ucd.property_set("DerivedCoreProperties.txt", "Case_Ignorable"))), 5),
        ("WORD_BREAK_IGNORED", "(u32, u32)", pairs(word_break_ignored), 5),
        ("SOFT_DOTTED", "(u32, u32)", pairs(ranges(ucd.property_set("PropList.txt", "Soft_Dotted"))), 5),
        ("COMBINING_CLASSES", "(u32, u32, bool)",
         [f"({hex4(a)}, {hex4(b)}, {'true' if k else 'false'})" for a, b, k in classes], 4),
        ("GREEK_LETTERS", "(u32, u32, u8)", [f"({hex4(c)}, {hex4(b)}, {f})" for c, b, f in greek], 5),
        ("FULL_WIDTH_RUNS", "(u32, u32, u32)", [f"({hex4(a)}, {hex4(b)}, {hex4(t)})" for a, b, t in width_runs], 4),
        ("SMALL_KANA", "(u32, u32)", pairs(SMALL_KANA), 5),
        ("MATH_ITALIC_RUNS", "(u32, u32, u32)", [f"({hex4(a)}, {hex4(b)}, {hex4(t)})" for a, b, t in MATH_ITALIC_RUNS], 4),
        ("UNICODE_16_ASSIGNED", "u32", [hex4(x) for x in toggles], 10),
    ]


def rust_table(name, element, items, per_line):
    """One table as Rust source: doc comment, `#[rustfmt::skip]`, constant, ending with a line feed."""
    doc = "\n".join("/// " + line if line else "///" for line in DOCS[name].split("\n"))
    body = "\n".join(
        "    " + " ".join(item + "," for item in items[i:i + per_line]) for i in range(0, len(items), per_line)
    )
    return f"{doc}\n#[rustfmt::skip]\nconst {name}: &[{element}] = &[\n{body}\n];\n"


def table_in_file(source, name):
    """The table `name` in transform.rs source, doc comment through `];` and its line feed, or None."""
    pattern = r"(?:^///[^\n]*\n)+#\[rustfmt::skip\]\nconst " + re.escape(name) + r": [^\n]*\n.*?^\];\n"
    match = re.search(pattern, source, re.M | re.S)
    return match.group(0) if match else None


def main():
    parser = argparse.ArgumentParser(description="Generate the data tables of transform.rs.")
    parser.add_argument("ucd_dir", help="directory with the Unicode 16.0.0 UCD files")
    parser.add_argument("--check", metavar="TRANSFORM_RS", help="compare with the tables in this file")
    args = parser.parse_args()
    tables = [(name, rust_table(name, *rest)) for name, *rest in build(Ucd(args.ucd_dir))]
    if not args.check:
        sys.stdout.reconfigure(encoding="utf-8", newline="\n")
        sys.stdout.write("\n".join(text for _, text in tables))
        return 0
    with open(args.check, encoding="utf-8", newline="") as file:
        source = file.read()
    differ = []
    for name, text in tables:
        found = table_in_file(source, name)
        if found is None:
            differ.append(f"{name}: missing")
        elif found != text:
            differ.append(f"{name}: differs")
    for line in differ:
        print(line)
    print(f"{len(tables) - len(differ)} of {len(tables)} tables match")
    return 1 if differ else 0


if __name__ == "__main__":
    sys.exit(main())
