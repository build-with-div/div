#!/usr/bin/env python3
"""Capture the natural size of `<input type=text>` and `<textarea>` in pinned Chromium 147.

Linux, in a network namespace whose only interface is loopback:

    unshare --user --map-root-user --net bash -c "ip link set lo up && \\
        python3 tools/qualification/capture_text_control_natural_size_oracle.py \\
        --chrome ~/openui-oracle/chrome/linux-147.0.7727.50/chrome-linux64/chrome \\
        --profile-root DIR --full-output FULL"

Windows, with the pinned Chrome-for-Testing 147.0.7727.50 (from Git Bash):

    PYTHONUTF8=1 python tools/qualification/capture_text_control_natural_size_oracle.py \\
        --chrome PATH\\chrome.exe --profile-root DIR --full-output FULL

The browser is the one of `oracle_browser.py`. The page is 1600x1200 CSS px.
Every case is one element in its own block `div` inside a 100000 px wide
container, so no width limit reaches it. No author width, height, margin,
padding or border is set on a control unless a pass-2 sweep says so; the
style is `font-family: F; font-size: S` plus the case's declarations.
Attributes are set with `setAttribute`, so invalid values reach the element
as written; a textarea's text is its child text.

Measurements per case: `getBoundingClientRect()` width and height;
`offsetWidth`/`offsetHeight`; `clientWidth`/`clientHeight`;
`scrollWidth`/`scrollHeight`; computed `width`, `height`, padding (top
right bottom left), border widths (top right bottom left) and `font-size`;
computed `font-family`.

Pass 1, every name of `text_control_font_names.all_names()` (the CSS
generic keywords quoted, Microsoft's and Apple's published font lists, the
Linux system fonts, and the recording system's own font names), at scale 1:

- two families per name, `"<name>", monospace` and `"<name>", serif`;
- font sizes `CORE_SIZES` (13.333, 16, 37.5 px);
- controls `CORE_CONTROLS`: input with no `size`, `size=1`, `size=7`;
  textarea with no `cols`/`rows`, `cols=1 rows=1`, `cols=7 rows=4`;
- presence: a probe `span` (`PROBE_TEXT` at 16 px, `white-space: pre`) in
  each family; the record keeps its `getBoundingClientRect().width`, that
  of the generic alone, and `CSS.getPlatformFontsForNode` for the probe
  ([family, PostScript name, glyph count] per font). A name is present when
  either probe's width or font list differs from its generic's, and absent
  otherwise.

The same matrix runs for the reference families: no `font-family` (`ua`, the
UA default) and each generic keyword alone, unquoted; `monospace` and
`serif` are the fallbacks alone.

Pass 2, at the families `ua`, each generic alone and `SECOND_PASS_NAMES`
(each as `"<name>", serif`), one sweep per dimension, the other settings
fixed as the sweep's `fixed` says:

- `font_size`: no font-size and 8, 10, 11, 13, 13.333, 16, 20, 24, 37.5 px,
  every core control;
- `size`: input `size` absent, 1, 2, 3, 5, 10, 20, 100, "0", "-1", "abc",
  "  7", "7px", "+5", "1e2", ""; font size unset and 16 px;
- `cols`, `rows`: textarea, the same values for one attribute with the
  other absent; font size unset and 16 px;
- `textarea_overflow`: textarea, 16 px, `scrollbar-width` auto, thin, none
  x `overflow-x` x `overflow-y`, each visible, hidden, auto, scroll, clip;
- `input_overflow`: input, 16 px, `scrollbar-width` x `overflow`;
- `writing_mode`: horizontal-tb, vertical-rl, vertical-lr x `box-sizing`
  content-box, border-box x font size unset and 16 px x `SHAPE_CONTROLS`
  (input with no `size` and `size=5`, textarea with no attributes and
  `cols=5 rows=3`);
- `spacing`: `letter-spacing` normal, 0px, 1px, 3px, -1px, 0.1em and
  `word-spacing` 5px, -2px, 1em, 16 px, `SHAPE_CONTROLS`;
- `line_height`: normal, 1, 1.5, 0.5, 20px, 150% x font size unset and
  16 px x `SHAPE_CONTROLS`;
- `block_size`: 16 px, `writing-mode` horizontal-tb, vertical-rl,
  vertical-lr x none, `block-size: 50px`, `min-block-size: 50px`,
  `max-block-size: 10px`, `height: 50px`, `min-height: 50px`,
  `max-height: 10px` x no inline size or `inline-size: 100px` x
  `SHAPE_CONTROLS`;
- `field_sizing`: fixed and content, 16 px, x `FIELD_CONTENTS` (empty;
  `value` of 1, 5 and 30 characters; `placeholder` of 1, 5 and 30
  characters; a two-line text, textarea only) x `SHAPE_CONTROLS`;
- `scale`: device scales 1.25, 1.5 and 2 (real zoom,
  `--force-device-scale-factor`, RFC 0010) x font size unset, 10, 13.333,
  16, 37.5 x every core control.

The capture runs twice with new browsers and the two runs must match. It
writes the full record to `--full-output` and the compact record to
`--output`, expands the compact record and checks that it equals the full
record.

Compact record (`chromium-<platform>.json`):

- `numbers` names the 19 numbers of a case, in order: rect width, rect
  height, offset width, offset height, client width, client height, scroll
  width, scroll height, computed width, computed height, padding top, right,
  bottom, left, border width top, right, bottom, left, computed font-size.
  Computed values are CSS px (the computed string is the number followed by
  `px`; an integer is written without a fraction).
- A table is `{"settings": [S0, S1, ...], "constant": {column: [value per
  setting]}, "varying": [column, ...], "rows": {key: [numbers]}}`. A column
  in `constant` has the same value for every row of the table at each
  setting. A row holds, for setting 0, then setting 1 and so on, the values
  of the `varying` columns in their order: the value of column `c` at
  setting `s` is `rows[key][s * len(varying) + varying.index(c)]`.
- `pass1.references`: a table whose settings are `[control, font size]`
  and whose keys are `ua` and the generics; `meta[key]` holds
  `computed_font_family` ({tag: value}), `probe_width` and `probe_fonts`.
- `pass1.names`: a table whose settings are `[fallback, control, font size]`.
  `order` lists every name with its sources. `fallback_row` is the row of
  the fallbacks alone (at a `monospace` setting the values of
  `references.rows.monospace` at that control and size, at a `serif` setting
  those of `references.rows.serif`), in the table's `varying` columns.
  `same_as_fallback` lists the names whose row is `fallback_row`; every
  other name has its own row in `rows`. `absent` lists the absent names;
  `present[name]` gives each present name's probes, `{fallback: [width,
  fonts]}` (an absent name's probe width and fonts are its generic's).
  `computed_font_family[name]` is `[value with monospace, value with
  serif]`, the same for input and textarea.
- `pass2.families`: per family key its `css`, `probe_width`, `probe_fonts`
  and `computed_font_family` ({tag: value}); `pass2.sweeps`: per sweep its
  `name`, `keys` (the varying settings after the family), `fixed` (the
  settings it keeps fixed) and a table whose settings are the key values,
  with one row per family key, in `family_order`.

The header's `font_files` identifies each font a probe used (of the
reference families, the present names and the pass-2 families):
`[family, PostScript name, SHA-256 of the font file, head.fontRevision]`,
the file found through the system (fontconfig on Linux; the system font
folder, whose files the font registry names, on Windows) by PostScript name
(name ID 6) or else by family (name ID 1 or 16); the revision is the 16.16
value with three decimals; SHA-256 and revision are null when no file
matches. A published record may also carry `recording_systems`, which names
the system it was recorded on, the system its values were checked against
and the differences that check found.

The full record (`--full-output`) has the same header; there, each name of
`pass1.names` is an object with `present`, `probe`, `computed_font_family`
and `rows` ({fallback: {control: {padding, border_width, sizes: {size:
[rect width, rect height, offset width, offset height, client width, client
height, scroll width, scroll height, computed width, computed height,
computed font-size]}}}}), and each pass-2 row is `[family, *keys, rect
width, ..., scroll height, computed width, computed height, padding,
border_width, computed font-size]` with the computed values as strings.
`expand()` turns the compact record into the full one.

`--case-set linux-type1` runs a small separate capture instead, for a Linux
system with extra system fonts (for example PostScript Type 1 packages): it
records which face Chrome uses for a few families and the natural control
sizes it gives. It writes only `text-control-linux-type1-<platform>.json` in
`--full-output` and nothing in `--output`. Families `TYPE1_FAMILIES` (the
initial family, with no `font-family`, so each control keeps its UA default;
four named families, each alone; six generic keywords) x font sizes
`CORE_SIZES` x controls `TYPE1_CONTROLS` x device scales `TYPE1_SCALES`
(real zoom above 1). Per case: the 19 `numbers`, the computed font-family,
and `fonts`, `CSS.getPlatformFontsForNode` ([family, PostScript name, glyph
count]) of a twin control in the same family, size and attributes holding
`PROBE_TEXT` (an empty control lays out no text; for a textarea, asked at
the inner editor of its user-agent shadow root), with the twin's rect
width and height. Per family: the probe of pass 1 (width and fonts, scale
1) and the computed font-family per tag. `font_files` gives, for each
distinct [family, PostScript name] reported, the files fontconfig lists for
that PostScript name: [family, PostScript name, SHA-256 of the file,
`head.fontRevision` (null unless the file is an sfnt), fontconfig
`fontformat`]; `--skip-font-hashes` leaves it out. The record holds no font
data, only numbers and names. The capture runs twice and the runs must match.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import re
import struct
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import oracle_browser as ob  # noqa: E402
import text_control_font_names as names  # noqa: E402

FIXTURE = ob.ROOT / "tests/fidelity/fixtures/text-control-natural-size-v1"
VIEWPORT = (1600, 1200)
PROBE_TEXT = "Hamburgefonstiv 0123456789"
PROBE_SIZE = 16
CORE_SIZES = [13.333, 16, 37.5]
FALLBACKS = ["monospace", "serif"]
CORE_CONTROLS = {
    "input": ("input", {}),
    "input-size-1": ("input", {"size": "1"}),
    "input-size-7": ("input", {"size": "7"}),
    "textarea": ("textarea", {}),
    "textarea-1x1": ("textarea", {"cols": "1", "rows": "1"}),
    "textarea-7x4": ("textarea", {"cols": "7", "rows": "4"}),
}
NUMBERS = ["rect_width", "rect_height", "offset_width", "offset_height", "client_width",
           "client_height", "scroll_width", "scroll_height", "computed_width",
           "computed_height", "padding_top", "padding_right", "padding_bottom", "padding_left",
           "border_top", "border_right", "border_bottom", "border_left", "font_size"]
BATCH = 1500

# Chosen from pass 1 of the Windows recording (GitHub windows-2025, workflow
# run 52312516246) and of the Linux recording; numbers are border-box widths
# and heights in px at 16 px with the serif fallback (input with no size,
# size=1, size=7; textarea with no attributes). The generics already stand
# for the fonts they resolve to (Windows: Times New Roman, Arial, Consolas,
# Comic Sans MS, Impact, Segoe UI, Cambria Math; Linux: DejaVu Serif, Sans,
# Sans Mono).
SECOND_PASS_NAMES = [
    # Names whose input width differs from that of the font they resolve to.
    # Windows: "Arial" and "Helvetica" both use Arial, input size=1 is 51 and
    # 17; "Times" uses Times New Roman (size=1 16 against 50); "Courier" uses
    # Courier New (size=1 18 against 20). Linux: all four are absent, and
    # "Helvetica", "Times" and "Courier" give 212, 19, 80 for the input and
    # 225 for the textarea where the serif fallback alone (and "Arial") gives
    # 210, 54, 104 and 186.
    "Arial", "Helvetica", "Times", "Courier",
    # A large fixed extra width at small `size`: Windows input size=1 is 97
    # for Segoe UI Historic and 77 for Cambria (Times New Roman: 50).
    "Segoe UI Historic", "Cambria",
    # Tall line boxes: Windows input heights 48, 42 and 33 (Times New Roman:
    # 24), textarea heights 90, 78 and 60 (42).
    "Sans Serif Collection", "Javanese Text", "Gabriola",
    # Symbol and icon fonts. Windows: Wingdings steps 17 px per character
    # (input 30, 132, 353); Symbol gives input size=1 16 and, on Linux, where it
    # is absent, the same widths as "Helvetica"; Segoe MDL2 Assets' probe falls
    # back to Times New Roman while its input height is 22 (Times New Roman:
    # 24).
    "Wingdings", "Symbol", "Segoe MDL2 Assets",
    # Windows: Bahnschrift has a fractional step (input 43, 93: 8.33 px per
    # character); Lucida Console is short (input height 22, textarea 38);
    # Yu Gothic is tall (input 32, textarea 58); SimSun's input is 24, 72, 176
    # with the textarea at Times New Roman's 181.
    "Bahnschrift", "Lucida Console", "Yu Gothic", "SimSun",
    # Linux system fonts no generic resolves to: Ubuntu (input 222, 32, 92),
    # Ubuntu Mono (196, 25, 79; textarea 201) and Ubuntu Sans (213, 32, 89;
    # textarea 211), against DejaVu Serif's 210, 54, 104 and 186.
    "Ubuntu", "Ubuntu Mono", "Ubuntu Sans",
]

ATTRIBUTE_VALUES = [None, "1", "2", "3", "5", "10", "20", "100",
                    "0", "-1", "abc", "  7", "7px", "+5", "1e2", ""]
PASS2_SIZES = [None, 8, 10, 11, 13, 13.333, 16, 20, 24, 37.5]
OVERFLOWS = ["visible", "hidden", "auto", "scroll", "clip"]
SCROLLBAR_WIDTHS = ["auto", "thin", "none"]
WRITING_MODES = ["horizontal-tb", "vertical-rl", "vertical-lr"]
BOX_SIZINGS = ["content-box", "border-box"]
SHAPE_CONTROLS = {
    "input": ("input", {}),
    "input-size-5": ("input", {"size": "5"}),
    "textarea": ("textarea", {}),
    "textarea-5x3": ("textarea", {"cols": "5", "rows": "3"}),
}
SPACINGS = [("letter-spacing", v) for v in ("normal", "0px", "1px", "3px", "-1px", "0.1em")] + \
           [("word-spacing", v) for v in ("5px", "-2px", "1em")]
LINE_HEIGHTS = ["normal", "1", "1.5", "0.5", "20px", "150%"]
BLOCK_SIZES = ["", "block-size:50px", "min-block-size:50px", "max-block-size:10px",
               "height:50px", "min-height:50px", "max-height:10px"]
INLINE_SIZES = ["", "inline-size:100px"]
FIELD_SIZINGS = ["fixed", "content"]
LONG = "The quick brown fox jumps over"
# (name, attribute, or "lines" for a textarea's child text, value)
FIELD_CONTENTS = [("empty", None, None), ("value-1", "value", "x"), ("value-5", "value", "Hello"),
                  ("value-30", "value", LONG), ("placeholder-1", "placeholder", "x"),
                  ("placeholder-5", "placeholder", "Hello"),
                  ("placeholder-30", "placeholder", LONG), ("lines-2", "lines", "two\nlines")]
SCALES = ["1.25", "1.5", "2"]
SCALE_SIZES = [None, 10, 13.333, 16, 37.5]

PAGE = ("<!DOCTYPE html><html><head><meta charset=utf-8><style>"
        "html,body{margin:0;background:white}#host{width:100000px}.cell{display:block}"
        "</style></head><body><div id=host></div><script>" + ob.SETTLE + """
window.build = cases => {
  const host = document.getElementById('host');
  host.textContent = '';
  cases.forEach((c, i) => {
    const cell = document.createElement('div');
    cell.className = 'cell';
    const e = document.createElement(c.tag);
    for (const [k, v] of Object.entries(c.attrs)) e.setAttribute(k, v);
    e.setAttribute('style', c.style);
    e.id = 'e' + i;
    if (c.text !== null) e.textContent = c.text;
    cell.appendChild(e);
    host.appendChild(cell);
  });
  return settle().then(() => cases.length);
};
window.measure = n => Array.from({length: n}, (_, i) => {
  const e = document.getElementById('e' + i);
  const r = e.getBoundingClientRect();
  const s = getComputedStyle(e);
  return [r.width, r.height, e.offsetWidth, e.offsetHeight, e.clientWidth, e.clientHeight,
          e.scrollWidth, e.scrollHeight, s.width, s.height,
          [s.paddingTop, s.paddingRight, s.paddingBottom, s.paddingLeft].join(' '),
          [s.borderTopWidth, s.borderRightWidth, s.borderBottomWidth, s.borderLeftWidth].join(' '),
          s.fontSize, s.fontFamily];
});
</script></body></html>""")


# --- cases ----------------------------------------------------------------------------


def quote(name: str) -> str:
    return '"' + name.replace("\\", "\\\\").replace('"', '\\"') + '"'


def case(family_css: str | None, size, tag: str, attrs: dict, declarations: str = "",
         text: str | None = None) -> dict:
    style = ("" if family_css is None else f"font-family:{family_css};") + \
        ("" if size is None else f"font-size:{size:g}px;") + declarations
    return {"tag": tag, "attrs": attrs, "style": style, "text": text}


def probe(family_css: str | None) -> dict:
    return case(family_css, PROBE_SIZE, "span", {}, "white-space:pre", PROBE_TEXT)


class Session:
    """One browser with the page loaded; measures lists of cases in batches."""

    def __init__(self, browser: ob.Browser):
        self.browser = browser
        browser.command("DOM.enable")
        browser.command("CSS.enable")

    def run(self, cases: list[dict], fonts_for=frozenset(),
            inner_editor: bool = False) -> tuple[list, dict]:
        """`inner_editor`: ask for a textarea's fonts at the first element of its user-agent
        shadow root (the inner editor), whose text the agent reaches; at the textarea
        itself it reports none."""
        rows, fonts = [], {}
        for start in range(0, len(cases), BATCH):
            batch = cases[start:start + BATCH]
            self.browser.evaluate(f"build({json.dumps(batch)})", await_promise=True)
            rows += self.browser.evaluate(f"measure({len(batch)})")
            wanted = [i for i in range(start, start + len(batch)) if i in fonts_for]
            if wanted:
                document = self.browser.command("DOM.getDocument", {
                    "depth": -1 if inner_editor else 0, "pierce": inner_editor})["root"]
                editors = inner_editors(document) if inner_editor else {}
                root = document["nodeId"]
                for i in wanted:
                    node = editors.get(f"e{i - start}") or self.browser.command(
                        "DOM.querySelector", {"nodeId": root, "selector": f"#e{i - start}"}
                    )["nodeId"]
                    used = self.browser.command("CSS.getPlatformFontsForNode", {"nodeId": node})
                    fonts[i] = [[f["familyName"], f.get("postScriptName", ""), f["glyphCount"]]
                                for f in used["fonts"]]
        return rows, fonts


def inner_editors(node: dict) -> dict:
    """{id: node id of the first element of the user-agent shadow root} of every textarea
    in a pierced CDP DOM tree."""
    out = {}
    if node.get("localName") == "textarea":
        attrs = node.get("attributes", [])
        ident = dict(zip(attrs[::2], attrs[1::2])).get("id")
        for shadow in node.get("shadowRoots", []):
            if shadow.get("shadowRootType") == "user-agent":
                first = next((c for c in shadow.get("children", []) if c.get("nodeType") == 1),
                             None)
                if ident and first is not None:
                    out[ident] = first["nodeId"]
    for child in [*node.get("children", []), *node.get("shadowRoots", [])]:
        out.update(inner_editors(child))
    return out


def tag_families(tags_rows) -> dict:
    """{tag: the one computed font-family of that tag's rows}."""
    out: dict = {}
    for tag, row in tags_rows:
        if out.setdefault(tag, row[-1]) != row[-1]:
            raise RuntimeError(f"computed font-family differs within a family: {tag} {row[-1]}")
    return out


def nest(keys_rows) -> tuple[dict, dict]:
    """Full-form {control: {padding, border_width, sizes}} and {tag: computed font-family}."""
    out: dict = {}
    for control, size, row in keys_rows:
        group = out.setdefault(control, {"padding": row[10], "border_width": row[11],
                                         "sizes": {}})
        if (group["padding"], group["border_width"]) != (row[10], row[11]):
            raise RuntimeError(f"padding or border differs between sizes: {control}")
        group["sizes"][f"{size:g}"] = row[:10] + [row[12]]
    return out, tag_families((CORE_CONTROLS[c][0], row) for c, _s, row in keys_rows)


def pass1(session: Session, system: list[str]) -> dict:
    """The full pass-1 record."""
    references = [("ua", None)] + [(g, g) for g in names.CSS_GENERICS]
    entries = names.all_names(system)
    cases: list[dict] = []
    probes: dict[tuple, int] = {}
    layout: list[tuple] = []

    def add_family(key, fallback, css):
        probes[(key, fallback)] = len(cases)
        cases.append(probe(css))
        for control, (tag, attrs) in CORE_CONTROLS.items():
            for size in CORE_SIZES:
                layout.append((key, fallback, control, size, len(cases)))
                cases.append(case(css, size, tag, attrs))

    for key, css in references:
        add_family(key, None, css)
    for entry in entries:
        for fallback in FALLBACKS:
            add_family(entry["name"], fallback, f"{quote(entry['name'])}, {fallback}")
    rows, fonts = session.run(cases, set(probes.values()))
    grouped: dict[tuple, list] = {}
    for key, fallback, control, size, index in layout:
        grouped.setdefault((key, fallback), []).append((control, size, rows[index]))

    reference_out = {}
    for key, _css in references:
        measured, family = nest(grouped[(key, None)])
        index = probes[(key, None)]
        reference_out[key] = {"computed_font_family": family, "probe_width": rows[index][0],
                              "probe_fonts": fonts[index], "rows": measured}
    out = []
    for entry in entries:
        name = entry["name"]
        present = False
        families, probe_out, measured_out = {}, {}, {}
        for fallback in FALLBACKS:
            index = probes[(name, fallback)]
            generic = reference_out[fallback]
            probe_out[fallback] = {"width": rows[index][0], "generic_width": generic["probe_width"],
                                   "fonts": fonts[index]}
            if rows[index][0] != generic["probe_width"] or fonts[index] != generic["probe_fonts"]:
                present = True
            measured_out[fallback], families[fallback] = nest(grouped[(name, fallback)])
        out.append({"name": name, "sources": entry["sources"], "present": present,
                    "probe": probe_out, "computed_font_family": families, "rows": measured_out})
    return {"references": reference_out, "names": out}


def pass2_families() -> list[tuple[str, str | None]]:
    return ([("ua", None)] + [(g, g) for g in names.CSS_GENERICS] +
            [(n, f"{quote(n)}, serif") for n in SECOND_PASS_NAMES])


def attrs_with(name: str, value) -> dict:
    return {} if value is None else {name: value}


def field_case(sizing, kind, value, tag, attrs) -> dict | None:
    if kind == "lines" and tag != "textarea":
        return None
    attrs, text = dict(attrs), None
    if kind == "placeholder" or (kind == "value" and tag == "input"):
        attrs[kind] = value
    elif kind is not None:
        text = value
    return {"tag": tag, "attrs": attrs, "declarations": f"field-sizing:{sizing}", "text": text}


def sweeps() -> list[dict]:
    """Every pass-2 sweep: name, keys, fixed, and settings [(key values, scale, size, tag,
    attrs, declarations, text)] (the family is added per family)."""
    out = []

    def sweep(name, keys, fixed, settings):
        out.append({"name": name, "keys": keys, "fixed": fixed, "settings": settings})

    controls = list(CORE_CONTROLS.items())
    shapes = list(SHAPE_CONTROLS.items())
    sweep("font_size", ["font_size", "control"], {}, [
        ((size, c), "1", size, t, a, "", None)
        for size in PASS2_SIZES for c, (t, a) in controls])
    sweep("size", ["font_size", "size"], {"tag": "input"}, [
        ((size, v), "1", size, "input", attrs_with("size", v), "", None)
        for size in (None, 16) for v in ATTRIBUTE_VALUES])
    for attr in ("cols", "rows"):
        sweep(attr, ["font_size", attr], {"tag": "textarea"}, [
            ((size, v), "1", size, "textarea", attrs_with(attr, v), "", None)
            for size in (None, 16) for v in ATTRIBUTE_VALUES])
    sweep("textarea_overflow", ["scrollbar_width", "overflow_x", "overflow_y"],
          {"tag": "textarea", "font_size": 16}, [
              ((sbw, ox, oy), "1", 16, "textarea", {},
               f"scrollbar-width:{sbw};overflow-x:{ox};overflow-y:{oy}", None)
              for sbw in SCROLLBAR_WIDTHS for ox in OVERFLOWS for oy in OVERFLOWS])
    sweep("input_overflow", ["scrollbar_width", "overflow"], {"tag": "input", "font_size": 16}, [
        ((sbw, o), "1", 16, "input", {}, f"scrollbar-width:{sbw};overflow:{o}", None)
        for sbw in SCROLLBAR_WIDTHS for o in OVERFLOWS])
    sweep("writing_mode", ["font_size", "writing_mode", "box_sizing", "control"], {}, [
        ((size, wm, bs, c), "1", size, t, a, f"writing-mode:{wm};box-sizing:{bs}", None)
        for size in (None, 16) for wm in WRITING_MODES for bs in BOX_SIZINGS
        for c, (t, a) in shapes])
    sweep("spacing", ["property", "value", "control"], {"font_size": 16}, [
        ((prop, v, c), "1", 16, t, a, f"{prop}:{v}", None)
        for prop, v in SPACINGS for c, (t, a) in shapes])
    sweep("line_height", ["font_size", "line_height", "control"], {}, [
        ((size, lh, c), "1", size, t, a, f"line-height:{lh}", None)
        for size in (None, 16) for lh in LINE_HEIGHTS for c, (t, a) in shapes])
    sweep("block_size", ["writing_mode", "block", "inline", "control"], {"font_size": 16}, [
        ((wm, block, inline, c), "1", 16, t, a,
         ";".join(d for d in (f"writing-mode:{wm}", block, inline) if d), None)
        for wm in WRITING_MODES for block in BLOCK_SIZES for inline in INLINE_SIZES
        for c, (t, a) in shapes])
    settings = []
    for sizing in FIELD_SIZINGS:
        for content, kind, value in FIELD_CONTENTS:
            for c, (t, a) in shapes:
                f = field_case(sizing, kind, value, t, a)
                if f is not None:
                    settings.append(((sizing, content, c), "1", 16, f["tag"], f["attrs"],
                                     f["declarations"], f["text"]))
    sweep("field_sizing", ["field_sizing", "content", "control"],
          {"font_size": 16, "contents": {n: [k, v] for n, k, v in FIELD_CONTENTS}}, settings)
    sweep("scale", ["scale", "font_size", "control"], {}, [
        ((scale, size, c), scale, size, t, a, "", None)
        for scale in SCALES for size in SCALE_SIZES for c, (t, a) in controls])
    return out


def pass2(chrome: Path, root: ob.ProfileRoot, path: Path, first: Session) -> dict:
    """The full pass-2 record."""
    fams = pass2_families()
    family_probes = [probe(css) for _key, css in fams]
    probe_rows, probe_fonts = first.run(family_probes, set(range(len(family_probes))))
    families = {key: {"css": css, "probe_width": probe_rows[i][0], "probe_fonts": probe_fonts[i]}
                for i, (key, css) in enumerate(fams)}
    all_sweeps = sweeps()
    by_scale: dict[str, list] = {}
    for s_index, s in enumerate(all_sweeps):
        for key, css in fams:
            for r_index, (_k, scale, size, tag, attrs, decl, text) in enumerate(s["settings"]):
                by_scale.setdefault(scale, []).append(
                    ((s_index, key, r_index), case(css, size, tag, attrs, decl, text)))
    measured: dict[tuple, list] = {}
    for scale, items in by_scale.items():
        if scale == "1":
            rows, _ = first.run([c for _i, c in items])
        else:
            with ob.Browser(chrome, *VIEWPORT, float(scale), root.profile()) as browser:
                browser.load(path)
                rows, _ = Session(browser).run([c for _i, c in items])
        for (ident, _c), row in zip(items, rows):
            measured[ident] = row
    for key in families:
        families[key]["computed_font_family"] = tag_families(
            (setting[3], measured[(s_index, key, r_index)])
            for s_index, s in enumerate(all_sweeps)
            for r_index, setting in enumerate(s["settings"]))
    out = []
    for s_index, s in enumerate(all_sweeps):
        rows = [[key, *setting[0], *measured[(s_index, key, r_index)][:-1]]
                for key, _css in fams for r_index, setting in enumerate(s["settings"])]
        out.append({"name": s["name"], "keys": ["family", *s["keys"]], "fixed": s["fixed"],
                    "rows": rows})
    return {"families": families, "sweeps": out}


# --- the compact form -----------------------------------------------------------------

PX = re.compile(r"-?\d+(\.\d+)?px")


def px_number(text: str):
    if not PX.fullmatch(text):
        raise RuntimeError(f"not a px value: {text!r}")
    value = int(text[:-2]) if "." not in text else float(text[:-2])
    if px_text(value) != text:
        raise RuntimeError(f"{text!r} does not survive as a number")
    return value


def px_text(value) -> str:
    return f"{value}px" if isinstance(value, int) else f"{value!r}px"


def numbers_of(values: list) -> list:
    """The 19 numbers of a full-form pass-2 measurement (13 values)."""
    rect = values[:8]
    width, height, padding, border, size = values[8:13]
    return [*rect, px_number(width), px_number(height),
            *(px_number(p) for p in padding.split(" ")),
            *(px_number(b) for b in border.split(" ")), px_number(size)]


def values_of(numbers: list) -> list:
    """The 13 full-form values of 19 numbers."""
    return [*numbers[:8], px_text(numbers[8]), px_text(numbers[9]),
            " ".join(px_text(v) for v in numbers[10:14]),
            " ".join(px_text(v) for v in numbers[14:18]), px_text(numbers[18])]


def table(settings: list, rows: dict[str, list[list]], extra: list[list] | None = None) -> dict:
    """A compact table of `rows` ({key: [19 numbers per setting]}); `extra` takes part in
    choosing the constant columns and is returned packed as `extra`."""
    every = list(rows.values()) + ([extra] if extra is not None else [])
    constant, varying = {}, []
    for c, column in enumerate(NUMBERS):
        per = [{row[s][c] for row in every} for s in range(len(settings))]
        if every and all(len(v) == 1 for v in per):
            constant[column] = [every[0][s][c] for s in range(len(settings))]
        else:
            varying.append(column)
    index = [NUMBERS.index(c) for c in varying]

    def pack(row):
        return [row[s][i] for s in range(len(settings)) for i in index]

    out = {"settings": settings, "constant": constant, "varying": varying,
           "rows": {k: pack(v) for k, v in rows.items()}}
    if extra is not None:
        out["extra"] = pack(extra)
    return out


def unpack(t: dict, packed: list) -> list[list]:
    """[19 numbers per setting] of one packed row of table `t`."""
    width = len(t["varying"])
    out = []
    for s in range(len(t["settings"])):
        row = []
        for column in NUMBERS:
            if column in t["constant"]:
                row.append(t["constant"][column][s])
            else:
                row.append(packed[s * width + t["varying"].index(column)])
        out.append(row)
    return out


def size_key(size) -> str:
    return f"{size:g}"


def full_to_numbers(rows: dict) -> list[list]:
    """Full-form {control: {padding, border_width, sizes}} -> [19 numbers per (control, size)]."""
    out = []
    for control in CORE_CONTROLS:
        group = rows[control]
        for size in CORE_SIZES:
            v = group["sizes"][size_key(size)]
            out.append(numbers_of(v[:10] + [group["padding"], group["border_width"], v[10]]))
    return out


def numbers_to_full(numbers: list[list]) -> dict:
    out: dict = {}
    i = 0
    for control in CORE_CONTROLS:
        for size in CORE_SIZES:
            v = values_of(numbers[i])
            i += 1
            group = out.setdefault(control, {"padding": v[10], "border_width": v[11],
                                             "sizes": {}})
            group["sizes"][size_key(size)] = v[:10] + [v[12]]
    return out


def compact(full: dict) -> dict:
    p1, p2 = full["pass1"], full["pass2"]
    ref_settings = [[c, s] for c in CORE_CONTROLS for s in CORE_SIZES]
    refs = table(ref_settings, {k: full_to_numbers(v["rows"]) for k, v in p1["references"].items()})
    refs["meta"] = {k: {"computed_font_family": v["computed_font_family"],
                        "probe_width": v["probe_width"], "probe_fonts": v["probe_fonts"]}
                    for k, v in p1["references"].items()}
    fallback_row = [row for f in FALLBACKS
                    for row in full_to_numbers(p1["references"][f]["rows"])]
    own, same, absent, present, families = {}, [], [], {}, {}
    for entry in p1["names"]:
        name = entry["name"]
        numbers = [row for f in FALLBACKS for row in full_to_numbers(entry["rows"][f])]
        if numbers == fallback_row:
            same.append(name)
        else:
            own[name] = numbers
        if entry["present"]:
            present[name] = {f: [entry["probe"][f]["width"], entry["probe"][f]["fonts"]]
                             for f in FALLBACKS}
        else:
            absent.append(name)
        cff = entry["computed_font_family"]
        if any(len(set(cff[f].values())) != 1 for f in FALLBACKS):
            raise RuntimeError(f"computed font-family differs between tags: {name}")
        families[name] = [next(iter(cff[f].values())) for f in FALLBACKS]
    names_table = table([[f, c, s] for f in FALLBACKS for c in CORE_CONTROLS for s in CORE_SIZES],
                        own, fallback_row)
    names_table["fallback_row"] = names_table.pop("extra")
    names_table.update({"order": [[e["name"], e["sources"]] for e in p1["names"]],
                        "same_as_fallback": same, "absent": absent, "present": present,
                        "computed_font_family": families})
    family_order = list(p2["families"])
    sweeps_out = []
    for s in p2["sweeps"]:
        width = len(s["keys"]) - 1
        settings, rows = [], {}
        for row in s["rows"]:
            key, values = row[0], row[1:1 + width]
            if key == family_order[0]:
                settings.append(values)
            rows.setdefault(key, []).append(numbers_of(row[1 + width:]))
        if list(rows) != family_order:
            raise RuntimeError(f"pass-2 rows are not in family order: {s['name']}")
        sweeps_out.append({"name": s["name"], "keys": s["keys"][1:], "fixed": s["fixed"],
                           **table(settings, rows)})
    header = {k: v for k, v in full.items() if k not in ("pass1", "pass2")}
    return {**header, "numbers": NUMBERS,
            "pass1": {"references": refs, "names": names_table},
            "pass2": {"families": p2["families"], "family_order": family_order,
                      "sweeps": sweeps_out}}


def expand(c: dict) -> dict:
    """The full record of a compact record."""
    refs, nt = c["pass1"]["references"], c["pass1"]["names"]
    references = {}
    for key, packed in refs["rows"].items():
        references[key] = {**refs["meta"][key], "rows": numbers_to_full(unpack(refs, packed))}
    per = len(CORE_CONTROLS) * len(CORE_SIZES)
    out_names = []
    for name, sources in nt["order"]:
        packed = nt["fallback_row"] if name in nt["same_as_fallback"] else nt["rows"][name]
        numbers = unpack(nt, packed)
        present = name in nt["present"]
        probe_out = {}
        for i, f in enumerate(FALLBACKS):
            generic = references[f]
            width, fonts = (nt["present"][name][f] if present
                            else [generic["probe_width"], generic["probe_fonts"]])
            probe_out[f] = {"width": width, "generic_width": generic["probe_width"],
                            "fonts": fonts}
        out_names.append({
            "name": name, "sources": sources, "present": present, "probe": probe_out,
            "computed_font_family": {f: {"input": v, "textarea": v}
                                     for f, v in zip(FALLBACKS, nt["computed_font_family"][name])},
            "rows": {f: numbers_to_full(numbers[i * per:(i + 1) * per])
                     for i, f in enumerate(FALLBACKS)}})
    sweeps_out = []
    for s in c["pass2"]["sweeps"]:
        rows = []
        for key in c["pass2"]["family_order"]:
            for setting, numbers in zip(s["settings"], unpack(s, s["rows"][key])):
                rows.append([key, *setting, *values_of(numbers)])
        sweeps_out.append({"name": s["name"], "keys": ["family", *s["keys"]], "fixed": s["fixed"],
                           "rows": rows})
    header = {k: v for k, v in c.items() if k not in ("numbers", "pass1", "pass2")}
    return {**header, "pass1": {"references": references, "names": out_names},
            "pass2": {"families": c["pass2"]["families"], "sweeps": sweeps_out}}


# --- the linux-type1 case set ---------------------------------------------------------

TYPE1_FAMILIES = [("initial", None)] + \
    [(n, quote(n)) for n in ("Arial", "Helvetica", "Times New Roman", "Courier New")] + \
    [(g, g) for g in ("serif", "sans-serif", "monospace", "system-ui", "cursive", "fantasy")]
TYPE1_CONTROLS = {
    "input": ("input", {}),
    "input-size-7": ("input", {"size": "7"}),
    "textarea": ("textarea", {}),
    "textarea-7x4": ("textarea", {"cols": "7", "rows": "4"}),
}
TYPE1_SCALES = ["1", "1.25"]


def text_twin(family_css: str | None, size, tag: str, attrs: dict) -> dict:
    """The control of `case(family_css, size, tag, attrs)` holding `PROBE_TEXT`."""
    if tag == "input":
        return case(family_css, size, tag, {**attrs, "value": PROBE_TEXT})
    return case(family_css, size, tag, attrs, text=PROBE_TEXT)


def capture_type1(chrome: Path, root: ob.ProfileRoot) -> dict:
    path = root.page("text-control-linux-type1.html", PAGE)
    families: dict = {key: {"css": css} for key, css in TYPE1_FAMILIES}
    tags: dict = {key: [] for key, _css in TYPE1_FAMILIES}
    out = []
    for scale in TYPE1_SCALES:
        cases, layout, probes, fonts_for = [], [], {}, set()
        for key, css in TYPE1_FAMILIES:
            if scale == "1":
                probes[key] = len(cases)
                fonts_for.add(len(cases))
                cases.append(probe(css))
            for control, (tag, attrs) in TYPE1_CONTROLS.items():
                for size in CORE_SIZES:
                    layout.append((key, control, tag, size, len(cases), len(cases) + 1))
                    fonts_for.add(len(cases) + 1)
                    cases += [case(css, size, tag, attrs), text_twin(css, size, tag, attrs)]
        with ob.Browser(chrome, *VIEWPORT, float(scale), root.profile()) as browser:
            browser.load(path)
            rows, fonts = Session(browser).run(cases, fonts_for, inner_editor=True)
        for key, index in probes.items():
            families[key].update(probe_width=rows[index][0], probe_fonts=fonts[index])
        for key, control, tag, size, empty, twin in layout:
            tags[key].append((tag, rows[empty]))
            out.append({"family": key, "scale": scale, "font_size": size, "control": control,
                        "numbers": numbers_of(rows[empty][:13]),
                        "computed_font_family": rows[empty][13], "fonts": fonts[twin],
                        "twin_rect": rows[twin][:2]})
    for key in families:
        families[key]["computed_font_family"] = tag_families(tags[key])
    return {"families": families, "cases": out}


def fc_escape(value: str) -> str:
    return re.sub(r"([\\:,=\-])", r"\\\1", value)


def fontconfig_identities(used: list[list]) -> list[list]:
    """[family, PostScript name, file SHA-256, `head.fontRevision`, fontconfig format] for
    each distinct [family, PostScript name] Chrome reported and each file fontconfig lists
    with that PostScript name (else with that family); the revision is null unless the
    file is an sfnt with a face of that PostScript name; [family, PostScript name, null,
    null, null] when fontconfig lists no file."""
    import hashlib

    out = []
    for family, postscript in sorted({(u[0], u[1]) for u in used}):
        pattern = f":postscriptname={fc_escape(postscript)}" if postscript else \
            f":family={fc_escape(family)}"
        listing = subprocess.run(["fc-list", "--format", "%{file}\\t%{fontformat}\\n", pattern],
                                 capture_output=True, text=True, check=True).stdout
        found = set()
        for line in listing.splitlines():
            file, _, fmt = line.partition("\t")
            data = Path(file).read_bytes()
            try:
                faces = names.font_file_faces(data)
            except struct.error:
                faces = []
            revisions = {r["revision"] for r in faces if "revision" in r and
                         (r.get(6) == postscript or len(faces) == 1)}
            revision = f"{revisions.pop() / 65536:.3f}" if len(revisions) == 1 else None
            found.add((hashlib.sha256(data).hexdigest(), revision, fmt or None))
        for digest, revision, fmt in sorted(found, key=str) or [(None, None, None)]:
            out.append([family, postscript, digest, revision, fmt])
    return out


def main_type1(args) -> int:
    root = ob.ProfileRoot(args.profile_root)
    record = ob.run_twice(lambda: capture_type1(args.chrome, root))
    used = [f for fam in record["families"].values() for f in fam["probe_fonts"]] + \
        [f for c in record["cases"] for f in c["fonts"]]
    full = ob.round_trip({
        "case_set": "linux-type1",
        "chromium": ob.CHROMIUM_VERSION,
        **ob.environment(),
        "method": "headless CDP, local file only; scale 1.25 at real zoom "
                  "(--force-device-scale-factor, RFC 0010); "
                  "tools/qualification/oracle_browser.py",
        "viewport": list(VIEWPORT),
        "page": PAGE,
        "probe": {"text": PROBE_TEXT, "font_size": PROBE_SIZE, "style": "white-space:pre"},
        "numbers": NUMBERS,
        "sizes": CORE_SIZES,
        "scales": TYPE1_SCALES,
        "controls": {k: {"tag": t, "attributes": a} for k, (t, a) in TYPE1_CONTROLS.items()},
        "font_files": None if args.skip_font_hashes else fontconfig_identities(used),
        **record,
    })
    name = f"text-control-linux-type1-{ob.host()}.json"
    size = ob.write_json(args.full_output / name, full)
    faces = {(f[0], f[1]) for f in used}
    empty = sum(not c["fonts"] for c in full["cases"])
    print(f"{ob.host()} linux-type1: {len(full['families'])} families, {len(full['cases'])} "
          f"cases ({empty} with no reported font), {len(faces)} distinct faces; "
          f"{name} {size} bytes")
    return 0


# --- main -----------------------------------------------------------------------------


def capture(chrome: Path, root: ob.ProfileRoot, system: list[str]) -> dict:
    path = root.page("text-control-natural-size.html", PAGE)
    with ob.Browser(chrome, *VIEWPORT, 1.0, root.profile()) as browser:
        browser.load(path)
        session = Session(browser)
        record = {"pass1": pass1(session, system)}
        record["pass2"] = pass2(chrome, root, path, session)
    return record


def used_fonts(record: dict) -> list[list]:
    """Every [family, PostScript name, glyph count] a probe of the record used."""
    p1, p2 = record["pass1"], record["pass2"]
    out = [f for r in p1["references"].values() for f in r["probe_fonts"]]
    out += [f for n in p1["names"] if n["present"] for p in n["probe"].values() for f in p["fonts"]]
    out += [f for fam in p2["families"].values() for f in fam["probe_fonts"]]
    return out


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ob.common_arguments(parser, FIXTURE)
    parser.add_argument("--case-set", choices=["full", "linux-type1"], default="full",
                        help="full: the oracle above; linux-type1: the small face capture")
    parser.add_argument("--skip-font-hashes", action="store_true",
                        help="linux-type1 only: open no font file (font_files is null)")
    args = parser.parse_args()
    if args.case_set == "linux-type1":
        return main_type1(args)
    root = ob.ProfileRoot(args.profile_root)
    system = names.system_font_names()
    record = ob.run_twice(lambda: capture(args.chrome, root, system))
    full = ob.round_trip({
        "chromium": ob.CHROMIUM_VERSION,
        **ob.environment(),
        "method": "headless CDP, local file only; scale 1 except the pass-2 scale sweep, "
                  "which runs at real zoom (--force-device-scale-factor, RFC 0010); "
                  "tools/qualification/oracle_browser.py",
        "viewport": list(VIEWPORT),
        "page": PAGE,
        "probe": {"text": PROBE_TEXT, "font_size": PROBE_SIZE, "style": "white-space:pre"},
        "core_sizes": CORE_SIZES,
        "core_controls": {k: {"tag": t, "attributes": a} for k, (t, a) in CORE_CONTROLS.items()},
        "shape_controls": {k: {"tag": t, "attributes": a} for k, (t, a) in SHAPE_CONTROLS.items()},
        "second_pass_names": SECOND_PASS_NAMES,
        "font_files": names.font_identities(used_fonts(record)),
        **record,
    })
    small = ob.round_trip(compact(full))
    if expand(small) != full:
        raise RuntimeError("the compact record does not expand to the full record")
    name = f"chromium-{ob.host()}.json"
    full_size = ob.write_json(args.full_output / name, full)
    size = ob.write_json(args.output / name, small)
    p1 = full["pass1"]
    count1 = (len(p1["references"]) + 2 * len(p1["names"])) * len(CORE_SIZES) * len(CORE_CONTROLS)
    count2 = sum(len(s["rows"]) for s in full["pass2"]["sweeps"])
    print(f"{ob.host()}: {len(p1['names'])} names, {sum(n['present'] for n in p1['names'])} "
          f"present; {count1} pass-1 cases, {count2} pass-2 cases; the compact record expands "
          f"to the full record; compact {size} bytes, full {full_size} bytes")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
