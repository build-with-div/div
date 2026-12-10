"""Build the candidate inputs for the style-facts-v1 oracle from specification pages.

The inputs are taken mechanically from a local, read-only specification pack.
Nothing is chosen by hand:

* every table whose class includes ``propdef`` gives property names (its
  ``Name`` row) and a value grammar (its ``Value`` and ``New values`` rows);
* every element whose class includes ``prod`` outside those tables gives type
  productions of the form ``<type> = grammar``;
* a property's keyword candidates are the identifiers in its grammar, after
  expanding ``<type>`` and ``<'property'>`` references through those
  productions, without function names or quoted literals;
* a property's sample values are the fixed ``TYPE_SAMPLES`` of the basic data
  types its expanded grammar references.

The pack is a directory of HTML files with a ``SOURCES`` file whose lines are
``url<TAB>final_url<TAB>date<TAB>licence<TAB>sha256<TAB>file``. The licence
field is an identifier, optionally followed by the basis for it in
parentheses. Every page is checked against its recorded hash, and the output
names each page's URL, final URL, file, hash and licence, so the result can be
attributed and the pack rebuilt.
"""

from __future__ import annotations

import hashlib
import json
import re
import sys
from html.parser import HTMLParser
from pathlib import Path

SCHEMA = "div-style-facts-candidates-v1"
CSS_WIDE = ("initial", "inherit", "unset", "revert", "revert-layer")
# Nonsense tokens. They're negative controls only for properties without a
# <custom-ident> in their grammar: Chrome accepts `qqnotakeyword` wherever a
# <custom-ident> is allowed.
CONTROLS = ("qqnotakeyword", "-qq-vendor-word", "none-none")
_IDENT = re.compile(r"-?[A-Za-z_][A-Za-z0-9_-]*")
_NAME = re.compile(r"-?[a-z][a-z0-9-]*")
_TYPE_REF = re.compile(r"<\s*([a-z][a-z0-9-]*)(?:\(\))?\s*(?:\[[^\]]*\])?\s*>")
_PROP_REF = re.compile(r"<\s*'([a-z-][a-z0-9-]*)'\s*>")
_PRODUCTION = re.compile(
    r"<\s*([a-z][a-z0-9-]*)(?:\(\))?\s*(?:\[[^\]]*\])?\s*>\s*=\s*(.*?)"
    r"(?=<\s*[a-z][a-z0-9-]*(?:\(\))?\s*(?:\[[^\]]*\])?\s*>\s*=|\Z)",
    re.S,
)
_VALUE_ROWS = ("value", "new values")
# One fixed sample per basic data type, used when a property's grammar
# references the type. Chosen per type, never per property.
TYPE_SAMPLES = {
    "length": ("7px",),
    "length-percentage": ("7px", "37%"),
    "percentage": ("37%",),
    "number": ("3",),
    "integer": ("3",),
    "alpha-value": ("0.5",),
    "color": ("rgb(1, 2, 3)",),
    "time": ("3s",),
    "angle": ("7deg",),
    "string": ('"qq"',),
}
_CELL_TAGS = ("th", "td")
SOURCE_FIELDS = ("url", "final_url", "date", "licence", "licence_basis", "sha256", "file")


class SourceError(Exception):
    pass


class _SpecParser(HTMLParser):
    """Collects propdef rows and production text. Handles omitted end tags."""

    def __init__(self) -> None:
        super().__init__(convert_charrefs=True)
        self.tables: list[list[tuple[str, str]]] = []
        self.productions: list[str] = []
        self._rows: list[tuple[str, str]] | None = None
        self._nested = 0
        self._cells: list[list[str]] | None = None
        self._cell: list[str] | None = None
        self._prod: list[str] | None = None
        self._prod_tag = ""
        self._prod_depth = 0

    # Propdef tables ---------------------------------------------------------
    def _end_cell(self) -> None:
        if self._cell is not None and self._cells is not None:
            self._cells.append(self._cell)
        self._cell = None

    def _end_row(self) -> None:
        self._end_cell()
        if self._cells is not None and self._rows is not None and len(self._cells) >= 2:
            label = " ".join("".join(self._cells[0]).split()).rstrip(":").strip().lower()
            text = " ".join("".join(self._cells[1]).split())
            self._rows.append((label, text))
        self._cells = None

    def handle_starttag(self, tag, attrs):
        classes = (dict(attrs).get("class") or "").split()
        if self._prod is not None:
            if tag == self._prod_tag:
                self._prod_depth += 1
            return
        if tag == "table":
            if self._rows is not None:
                self._nested += 1
            elif "propdef" in classes:
                self._rows = []
            return
        if self._rows is not None:
            if self._nested:
                return
            if tag == "tr":
                self._end_row()
                self._cells = []
            elif tag in _CELL_TAGS and self._cells is not None:
                self._end_cell()
                self._cell = []
            return
        if "prod" in classes and tag in ("pre", "div", "p", "span", "code"):
            self._prod = []
            self._prod_tag = tag
            self._prod_depth = 0

    def handle_endtag(self, tag):
        if self._prod is not None:
            if tag == self._prod_tag:
                if self._prod_depth:
                    self._prod_depth -= 1
                else:
                    self.productions.append("".join(self._prod))
                    self._prod = None
            return
        if self._rows is None:
            return
        if tag == "table":
            if self._nested:
                self._nested -= 1
                return
            self._end_row()
            self.tables.append(self._rows)
            self._rows = None
        elif not self._nested:
            if tag in _CELL_TAGS:
                self._end_cell()
            elif tag in ("tr", "tbody", "thead"):
                self._end_row()

    def handle_data(self, data):
        if self._prod is not None:
            self._prod.append(data)
        elif self._cell is not None and not self._nested:
            self._cell.append(data)


def own_keywords(text: str) -> list[str]:
    """Identifiers written directly in a grammar: no types, functions or quoted literals."""
    if text.lower().startswith("see "):
        return []
    stripped = re.sub(r"<[^<>]*>", " ", text)
    stripped = re.sub(r"'[^']*'|\"[^\"]*\"", " ", stripped)
    found = set()
    for match in _IDENT.finditer(stripped):
        end = match.end()
        rest = stripped[end:].lstrip(" ")
        if rest.startswith("("):
            continue
        word = match.group(0)
        if word.lower() == word:
            found.add(word)
    return sorted(found)


def type_refs(text: str) -> list[str]:
    return sorted(set(_TYPE_REF.findall(text)))


def property_refs(text: str) -> list[str]:
    return sorted(set(_PROP_REF.findall(text)))


def productions(texts: list[str]) -> dict[str, list[str]]:
    found: dict[str, list[str]] = {}
    for text in texts:
        for name, grammar in _PRODUCTION.findall(" ".join(text.split())):
            found.setdefault(name, []).append(grammar.strip())
    return found


def property_names(text: str) -> list[str]:
    return sorted({n for n in (p.strip() for p in text.split(",")) if _NAME.fullmatch(n)})


def expand(
    grammars: list[str], types: dict[str, list[str]], values: dict[str, list[str]]
) -> tuple[list[str], list[str]]:
    """Keywords and referenced type names of grammars, following references once each."""
    words: set[str] = set()
    pending = list(grammars)
    seen_types: set[str] = set()
    seen_props: set[str] = set()
    while pending:
        grammar = pending.pop()
        words.update(own_keywords(grammar))
        for name in type_refs(grammar):
            if name not in seen_types:
                seen_types.add(name)
                pending.extend(types.get(name, ()))
        for name in property_refs(grammar):
            if name not in seen_props:
                seen_props.add(name)
                pending.extend(values.get(name, ()))
    return sorted(words), sorted(seen_types)


def samples_for(type_names: list[str]) -> list[str]:
    return sorted({value for name in type_names for value in TYPE_SAMPLES.get(name, ())})


def read_pack(pack: Path) -> list[dict]:
    pages = []
    for line in (pack / "SOURCES").read_text(encoding="utf-8").splitlines():
        if not line.strip() or line.startswith("#"):
            continue
        fields = line.split("\t")
        if len(fields) != 6:
            raise SourceError(f"bad SOURCES line: {line[:80]!r}")
        url, final_url, date, licence_field, sha256, name = fields
        body = (pack / name).read_bytes()
        if hashlib.sha256(body).hexdigest() != sha256:
            raise SourceError(f"hash mismatch for {name}")
        licence, basis = split_licence(licence_field)
        pages.append(
            {
                "url": url,
                "final_url": final_url,
                "date": date,
                "licence": licence,
                "licence_basis": basis,
                "sha256": sha256,
                "file": name,
                "body": body,
            }
        )
    return pages


def split_licence(field: str) -> tuple[str, str]:
    """``Id (basis)`` -> (Id, basis); a bare id was stated on the page itself."""
    field = field.strip()
    if field.endswith(")") and " (" in field:
        licence, basis = field[:-1].split(" (", 1)
        return licence.strip(), basis.strip()
    return field, "stated on the page"


def build(pack: Path) -> dict:
    values: dict[str, list[str]] = {}
    origin: dict[str, set[str]] = {}
    types: dict[str, list[str]] = {}
    used: dict[str, dict] = {}
    for page in read_pack(pack):
        parser = _SpecParser()
        parser.feed(page["body"].decode("utf-8", "replace"))
        parser.close()
        page_types = productions(parser.productions)
        for name, grammars in page_types.items():
            types.setdefault(name, []).extend(grammars)
        if page_types:
            used[page["url"]] = page
        for rows in parser.tables:
            names = [n for label, text in rows if label == "name" for n in property_names(text)]
            grammars = [text for label, text in rows if label in _VALUE_ROWS]
            for name in names:
                values.setdefault(name, []).extend(grammars)
                origin.setdefault(name, set()).add(page["url"])
                used[page["url"]] = page
    return {
        "schema": SCHEMA,
        "sources": [
            {k: used[url][k] for k in SOURCE_FIELDS} for url in sorted(used)
        ],
        "css_wide": list(CSS_WIDE),
        "controls": list(CONTROLS),
        "type_samples": {name: list(samples) for name, samples in sorted(TYPE_SAMPLES.items())},
        "properties": {name: _entry(values[name], types, values, origin[name]) for name in sorted(values)},
    }


def _entry(grammars, types, values, specs) -> dict:
    keywords, type_names = expand(grammars, types, values)
    return {"keywords": keywords, "samples": samples_for(type_names), "specs": sorted(specs)}


def main(argv: list[str]) -> int:
    if len(argv) != 2:
        print("usage: spec_candidates.py <spec-pack-dir> <out.json>", file=sys.stderr)
        return 2
    result = build(Path(argv[0]))
    Path(argv[1]).write_bytes((json.dumps(result, indent=1, sort_keys=True) + "\n").encode("utf-8"))
    print(f"{len(result['properties'])} properties from {len(result['sources'])} pages")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
