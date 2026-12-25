"""Lower the reviewed collapsed-table cases to typed native descriptors, offline.

Usage, from any directory:

    python3 -B lower_guards.py            write every generated file
    python3 -B lower_guards.py --check    verify them; write nothing

The inputs are `original/guard-plan.json` and the HTML files it names, plus the
five neighbouring cases defined in `NEIGHBOR_CASES`. The outputs are:

- `neighbors/<name>.html`: the source of each neighbouring case;
- `oracle/<name>.html`: each case with a stable probe identity on every element
  inside `body`, and with the element tree, text and author styles unchanged;
- `fixtures.json`: one typed DOM and style descriptor per case, which the native
  example `native_collapsed_table.rs` applies without an HTML or CSS parser.

This is not a browser. It reads the small part of HTML and CSS that the cases
use and raises `LoweringError` for everything else, so that a new case can never
be lowered approximately.

Specifications followed:

- HTML Standard: "Tables" (content models, tag omission, attributes common to
  `td` and `th`), "Common microsyntaxes" (non-negative integers), and
  "Rendering" sections 15.3.2, 15.3.3, 15.3.6 and 15.3.8 (user-agent styles);
- CSS Tables 3, appendix 10.1 (the user-agent `gray` border of a table), and
  CSS 2.2 chapter 17 (table display types, `border-spacing`, collapsed tracks);
- CSS Backgrounds 3, sections 2.10 and 3.1 to 3.4 (background and border);
- CSS Color 4, sections 3.3, 4.2, 5.1, 5.2, 6.1 and 6.4 (`opacity` and colours);
- CSS Cascade 5, sections 6.1 and 7 (cascade order, `initial`, `inherit`);
- Selectors 4, sections 3.7, 13.3 and 15 (white space, child-indexed classes,
  specificity).

The files already recorded in this folder fix the exact form of each output, the
initial font, and the typed form of the font, multi-column, transform, position,
writing-mode and fragmentation properties.
"""

from __future__ import annotations

import argparse
import hashlib
import html
import json
import os
import re
import sys
from collections.abc import Callable, Iterator
from dataclasses import dataclass, field
from html.parser import HTMLParser
from pathlib import Path
from typing import NoReturn

HERE = Path(__file__).resolve().parent

StyleValue = str | int | float | list[int | float]
"""A typed style value in the form the native example reads."""

Styles = dict[str, StyleValue]
"""Longhand property names mapped to their typed values."""


class LoweringError(ValueError):
    """An input this tool can't lower exactly."""


WHITE_SPACE = " \t\n\f\r"
"""The only white space in HTML markup and in CSS (Selectors 4, section 3.7).

Python's own `strip`, `split` and `\\s` also match other characters, such as the
non-breaking space, which is ordinary text here.
"""


# --- Document tree ---------------------------------------------------------

AUTHORED = "authored"
PARSER_INSERTED = "html-parser"

VOID_ELEMENTS = frozenset({"meta", "col"})
HEAD_ELEMENTS = frozenset({"meta", "style"})
ROW_GROUPS = frozenset({"thead", "tbody", "tfoot"})
FLOW_ELEMENTS = frozenset({"div", "section", "table"})

CHILD_ELEMENTS = {
    "body": FLOW_ELEMENTS,
    "div": FLOW_ELEMENTS,
    "section": FLOW_ELEMENTS,
    "caption": FLOW_ELEMENTS,
    "td": FLOW_ELEMENTS,
    "table": ROW_GROUPS | {"caption", "colgroup"},
    "colgroup": frozenset({"col"}),
    "thead": frozenset({"tr"}),
    "tbody": frozenset({"tr"}),
    "tfoot": frozenset({"tr"}),
    "tr": frozenset({"td"}),
}
"""The child elements accepted in each element (HTML Standard, "Tables")."""

TEXT_CONTAINERS = frozenset({"body", "div", "section", "caption", "td", "style"})
"""Elements whose content model lets them hold text that isn't white space."""

WRAPPER_TAGS = ("<html>", "<head>", "</head>", "<body>", "</body>", "</html>")
"""The optional wrapper tags, in the only order a document can use them."""


@dataclass(eq=False)
class Element:
    """One HTML element. Two elements are equal only if they are the same."""

    tag: str
    attributes: dict[str, str] = field(default_factory=dict)
    origin: str = AUTHORED
    parent: Element | None = field(default=None, repr=False)
    children: list[Element | str] = field(default_factory=list)

    def append(self, child: Element) -> Element:
        """Add `child` as the last child and return it."""
        child.parent = self
        self.children.append(child)
        return child

    def child_elements(self) -> list[Element]:
        """The children that are elements, in document order."""
        return [child for child in self.children if isinstance(child, Element)]

    def descendants(self) -> Iterator[Element]:
        """Every element below this one, in document order."""
        for child in self.child_elements():
            yield child
            yield from child.descendants()


@dataclass(frozen=True)
class Document:
    """The two parts of a parsed document.

    Both count as authored even when their tags are omitted: the native document
    supplies its own body, so there is no inserted element to record.
    """

    head: Element
    body: Element


class DocumentParser(HTMLParser):
    """Builds a `Document` from the tokens of the standard library's parser.

    It supplies the tags that "Tables" in the HTML Standard lets authors omit
    and the cases do omit: a `tbody` start tag before a `tr`, and its end tag. The
    `html`, `head` and `body` tags are optional too. Any other construct whose tree
    depends on error recovery is refused, and so is white space before the body,
    which doesn't belong to it. `check_markup` must have accepted the source.
    """

    def __init__(self) -> None:
        super().__init__(convert_charrefs=True)
        self.document = Document(Element("head"), Element("body"))
        self._has_doctype = False
        self._position = -1
        self._open = [self.document.head]

    def finish(self) -> Document:
        """End the input and return the document."""
        self.close()
        if not self._has_doctype:
            self._fail("missing <!doctype html>")
        if len(self._open) > 1:
            self._fail(f"<{self._open[-1].tag}> is not closed")
        return self.document

    def handle_decl(self, decl: str) -> None:
        if self._has_doctype or self._position >= 0:
            self._fail(f"<!{decl}> is out of place")
        self._has_doctype = True

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        attributes: dict[str, str] = {}
        for name, value in attrs:
            if name in attributes:
                self._fail(f"<{tag}> has two {name!r} attributes")
            attributes[name] = value or ""
        if f"<{tag}>" in WRAPPER_TAGS:
            if attributes:
                self._fail(f"attributes on <{tag}> are not supported")
            self._pass_wrapper(f"<{tag}>")
            return
        if tag in HEAD_ELEMENTS:
            if self._position >= WRAPPER_TAGS.index("</head>"):
                self._fail(f"<{tag}> outside the head")
            self._position = WRAPPER_TAGS.index("<head>")
            parent = self._open[-1]
        else:
            self._enter_body()
            parent = self._parent_for(tag)
        element = parent.append(Element(tag, attributes))
        if tag not in VOID_ELEMENTS:
            self._open.append(element)

    def handle_endtag(self, tag: str) -> None:
        if f"</{tag}>" in WRAPPER_TAGS:
            self._pass_wrapper(f"</{tag}>")
            return
        if tag == "table" and self._open[-1].origin == PARSER_INSERTED:
            self._open.pop()
        if len(self._open) == 1 or self._open[-1].tag != tag:
            self._fail(f"</{tag}> does not close the current element")
        self._open.pop()

    def handle_data(self, data: str) -> None:
        if self._open[-1].tag != "style":
            if self._position < WRAPPER_TAGS.index("<body>"):
                self._fail("text before the body")
            self._enter_body()
        current = self._open[-1]
        if current.tag not in TEXT_CONTAINERS and data.strip(WHITE_SPACE):
            self._fail(f"text directly inside <{current.tag}>")
        if current.children and isinstance(current.children[-1], str):
            current.children[-1] += data
        else:
            current.children.append(data)

    def _pass_wrapper(self, token: str) -> None:
        """Move past one of the optional `html`, `head` and `body` tags."""
        position = WRAPPER_TAGS.index(token)
        if position <= self._position or len(self._open) > 1:
            self._fail(f"{token} is out of place")
        self._position = position
        if position >= WRAPPER_TAGS.index("<body>"):
            self._open = [self.document.body]

    def _enter_body(self) -> None:
        """Start the body if its start tag was omitted."""
        if self._position >= WRAPPER_TAGS.index("</body>"):
            self._fail("content after </body>")
        if self._position < WRAPPER_TAGS.index("<body>"):
            self._pass_wrapper("<body>")

    def _parent_for(self, tag: str) -> Element:
        """The parent of a new `tag` element, with an omitted `tbody` supplied."""
        current = self._open[-1]
        if current.origin == PARSER_INSERTED and tag in ROW_GROUPS:
            self._open.pop()
            current = self._open[-1]
        elif current.tag == "table" and tag == "tr":
            current = current.append(Element("tbody", origin=PARSER_INSERTED))
            self._open.append(current)
        if tag not in CHILD_ELEMENTS.get(current.tag, frozenset()):
            self._fail(f"<{tag}> is not supported inside <{current.tag}>")
        if tag == "table" and any(element.tag == "caption" for element in self._open):
            self._fail("a <caption> can't contain a <table>")
        return current

    def _fail(self, message: str) -> NoReturn:
        line, column = self.getpos()
        raise LoweringError(f"line {line}, column {column + 1}: {message}")


MARKUP = re.compile(
    rf"""
    <!doctype[ ]html>
    | <[a-z][a-z0-9]*(?:[{WHITE_SPACE}]+[a-z-]+="[^"<>]*")*>
    | </[a-z][a-z0-9]*>
    | &(?:amp|lt|gt|quot|nbsp);
    """,
    re.ASCII | re.IGNORECASE | re.VERBOSE,
)
"""Every form of markup a document can use.

`html.parser` repairs other forms, and not always as a browser does.
"""


def check_markup(source: str) -> None:
    """Refuse a `<` or `&` that doesn't start `MARKUP`, and control characters."""
    for match in re.finditer(r"[<&\x00-\x08\x0b\r\x0e-\x1f\x7f]", source):
        if not MARKUP.match(source, match.start()):
            line = source.count("\n", 0, match.start()) + 1
            excerpt = source[match.start() :][:40]
            raise LoweringError(f"line {line}: unsupported markup at {excerpt!r}")


def parse_document(source: str) -> Document:
    """Parse one complete HTML document."""
    check_markup(source)
    parser = DocumentParser()
    parser.feed(source)
    return parser.finish()


# --- Colours, lengths and keywords -----------------------------------------

NUMBER = r"[+-]?(?:[0-9]*\.)?[0-9]+"

COMPONENT = rf"[^{WHITE_SPACE}()]+(?:\([^()]*\))?"
"""One component of a property value: a word, or a function without nesting."""

NAMED_COLORS = {
    "black": (0, 0, 0),
    "gray": (128, 128, 128),
    "white": (255, 255, 255),
}
"""The named colours in use (CSS Color 4, "Named Colors")."""

CURRENT_COLOR = "currentColor"
"""The native example's spelling of the `currentcolor` keyword."""

LINE_WIDTHS = {"thin": 1.0, "medium": 3.0, "thick": 5.0}
"""The `<line-width>` keywords in pixels (CSS Backgrounds 3, section 3.3)."""

LINE_STYLES = frozenset(
    {
        "none",
        "hidden",
        "dotted",
        "dashed",
        "solid",
        "double",
        "groove",
        "ridge",
        "inset",
        "outset",
    }
)
"""The `<line-style>` keywords (CSS Backgrounds 3, section 3.2)."""


def parse_number(text: str) -> float:
    """Convert a CSS number without an exponent."""
    if not re.fullmatch(NUMBER, text):
        raise LoweringError(f"unsupported number {text!r}")
    return float(text)


def parse_length(text: str) -> float:
    """Convert a pixel length, or a zero without a unit, to pixels."""
    if text.endswith("px"):
        return parse_number(text.removesuffix("px"))
    if re.fullmatch(NUMBER, text) and float(text) == 0:
        return 0.0
    raise LoweringError(f"unsupported length {text!r}")


def parse_non_negative_length(text: str) -> float:
    """Convert a length for a property that refuses negative values."""
    length = parse_length(text)
    if length < 0:
        raise LoweringError(f"negative length {text!r}")
    return length


def parse_line_width(text: str) -> float:
    """Convert a border width (CSS Backgrounds 3, section 3.3)."""
    if text in LINE_WIDTHS:
        return LINE_WIDTHS[text]
    return parse_non_negative_length(text)


def parse_color(text: str) -> list[int | float]:
    """Convert a colour to red, green and blue bytes and an alpha in [0, 1].

    It accepts the named colours in `NAMED_COLORS`, three or six hexadecimal
    digits, and the comma-separated `rgb()` and `rgba()` forms with whole numbers.
    Channels and alpha are clamped to their ranges (CSS Color 4, sections 4.2 and
    5.1). A colour written without alpha is opaque.
    """
    text = text.lower()
    if text in NAMED_COLORS:
        return [*NAMED_COLORS[text], 1]
    if re.fullmatch(r"#(?:[0-9a-f]{3}|[0-9a-f]{6})", text):
        digits = text[1:]
        if len(digits) == 3:
            digits = "".join(digit * 2 for digit in digits)
        return [*bytes.fromhex(digits), 1]
    function = re.fullmatch(r"rgba?\(([^()]*)\)", text)
    if function is None:
        raise LoweringError(f"unsupported colour {text!r}")
    arguments = [part.strip(WHITE_SPACE) for part in function[1].split(",")]
    if len(arguments) not in (3, 4):
        raise LoweringError(f"unsupported colour {text!r}")
    color: list[int | float] = []
    for argument in arguments[:3]:
        channel = parse_number(argument)
        if not channel.is_integer():
            raise LoweringError(f"fractional channel in colour {text!r}")
        color.append(min(max(int(channel), 0), 255))
    color.append(parse_opacity(arguments[3]) if len(arguments) == 4 else 1)
    return color


def parse_border_color(text: str) -> StyleValue:
    """Convert a border colour, which can also be `currentcolor`."""
    if text.lower() == "currentcolor":
        return CURRENT_COLOR
    return parse_color(text)


def parse_opacity(text: str) -> float:
    """Convert a number and clamp it to [0, 1], for `opacity` and for alpha."""
    return min(max(parse_number(text), 0.0), 1.0)


def parse_line_height(text: str) -> StyleValue:
    """Convert `normal` or a pixel length."""
    return text if text == "normal" else parse_non_negative_length(text)


def parse_column_count(text: str) -> int:
    """Convert a positive whole number of columns."""
    if not re.fullmatch(r"0*[1-9][0-9]*", text):
        raise LoweringError(f"unsupported column count {text!r}")
    return int(text)


def parse_translation(text: str) -> list[int | float]:
    """Convert `translate(x, y)` to its two pixel offsets."""
    function = re.fullmatch(r"translate\(([^(),]*),([^(),]*)\)", text)
    if function is None:
        raise LoweringError(f"unsupported transform {text!r}")
    return [parse_length(offset.strip(WHITE_SPACE)) for offset in function.groups()]


def keyword(*accepted: str) -> Callable[[str], StyleValue]:
    """A converter that accepts only the given keywords."""

    def parse_keyword(text: str) -> StyleValue:
        if text not in accepted:
            raise LoweringError(f"unsupported keyword {text!r}")
        return text

    return parse_keyword


# --- Declarations ----------------------------------------------------------

SIDES = ("top", "right", "bottom", "left")

INITIAL_FONT_WEIGHT = 400

INITIAL_VALUES: Styles = {"text-indent": 0}
"""Typed initial values of the properties that a rule sets to `initial`."""

CSS_WIDE_KEYWORDS = frozenset({"initial", "inherit"})

BORDER_PARTS: dict[str, Callable[[str], StyleValue]] = {
    "width": parse_line_width,
    "style": keyword(*LINE_STYLES),
    "color": parse_border_color,
}

LONGHANDS: dict[str, Callable[[str], StyleValue]] = {
    "display": keyword(
        "block",
        "table",
        "table-caption",
        "table-column-group",
        "table-column",
        "table-header-group",
        "table-row-group",
        "table-footer-group",
        "table-row",
        "table-cell",
    ),
    "box-sizing": keyword("border-box"),
    "width": parse_non_negative_length,
    "height": parse_non_negative_length,
    "position": keyword("relative"),
    "left": parse_length,
    "top": parse_length,
    "color": parse_color,
    "background-color": parse_color,
    "opacity": parse_opacity,
    "transform": parse_translation,
    "visibility": keyword("collapse"),
    "line-height": parse_line_height,
    "text-align": keyword("center"),
    "text-indent": parse_length,
    "vertical-align": keyword("middle"),
    "writing-mode": keyword(
        "horizontal-tb", "vertical-rl", "vertical-lr", "sideways-rl", "sideways-lr"
    ),
    "direction": keyword("ltr", "rtl"),
    "border-collapse": keyword("collapse", "separate"),
    "column-count": parse_column_count,
    "column-gap": parse_non_negative_length,
    "break-inside": keyword("avoid"),
    **{f"margin-{side}": parse_length for side in SIDES},
    **{f"padding-{side}": parse_non_negative_length for side in SIDES},
    **{
        f"border-{side}-{part}": parse
        for side in SIDES
        for part, parse in BORDER_PARTS.items()
    },
}
"""The converter of each longhand property that takes one component."""

BOX_SHORTHANDS = {
    "margin": "margin-{}",
    "padding": "padding-{}",
    "border-width": "border-{}-width",
    "border-style": "border-{}-style",
    "border-color": "border-{}-color",
}
"""Shorthands that take one to four components, with their longhand names."""


def split_components(value: str) -> list[str]:
    """Split a property value at the whitespace outside parentheses."""
    if not re.fullmatch(rf"{COMPONENT}(?:[{WHITE_SPACE}]+{COMPONENT})*", value):
        raise LoweringError(f"unsupported value {value!r}")
    return re.findall(COMPONENT, value)


def expand_box(components: list[str]) -> dict[str, str]:
    """Assign one to four components to the four sides.

    CSS Backgrounds 3, section 3.3, states the rule for border widths. `margin`
    and `padding` use the same one.
    """
    if len(components) > 4:
        raise LoweringError("more than four components")
    top = components[0]
    right = components[1] if len(components) > 1 else top
    bottom = components[2] if len(components) > 2 else top
    left = components[3] if len(components) > 3 else right
    return dict(zip(SIDES, (top, right, bottom, left)))


def parse_border(components: list[str]) -> dict[str, StyleValue]:
    """Read the width, style and colour of a border shorthand, in any order.

    An omitted part takes its initial value: `medium`, `none` or `currentcolor`
    (CSS Backgrounds 3, section 3.4).
    """
    given: dict[str, StyleValue] = {}
    for component in components:
        if component in LINE_STYLES:
            part = "style"
        elif component in LINE_WIDTHS or re.match(r"[+\-.0-9]", component):
            part = "width"
        else:
            part = "color"
        if part in given:
            raise LoweringError(f"second border {part} {component!r}")
        given[part] = BORDER_PARTS[part](component)
    return {
        "width": LINE_WIDTHS["medium"],
        "style": "none",
        "color": CURRENT_COLOR,
        **given,
    }


def expand_declaration(name: str, value: str) -> Styles:
    """Convert one declaration to the typed longhands it sets.

    A shorthand also resets longhands the native example has no input for, such
    as `border-image` and `background-image`. They already hold their initial
    values there, so the descriptor doesn't repeat them.
    """
    value = value.lower()
    if name in LONGHANDS:
        if value == "initial" and name in INITIAL_VALUES:
            return {name: INITIAL_VALUES[name]}
        if value == "inherit":
            return {name: value}
    if value in CSS_WIDE_KEYWORDS:
        raise LoweringError(f"unsupported keyword {value!r}")
    components = split_components(value)
    if name in BOX_SHORTHANDS:
        longhands = {
            BOX_SHORTHANDS[name].format(side): component
            for side, component in expand_box(components).items()
        }
        return {
            longhand: LONGHANDS[longhand](component)
            for longhand, component in longhands.items()
        }
    if name in ("border", *(f"border-{side}" for side in SIDES)):
        sides = SIDES if name == "border" else (name.removeprefix("border-"),)
        parts = parse_border(components)
        return {
            f"border-{side}-{part}": typed
            for side in sides
            for part, typed in parts.items()
        }
    if name == "border-spacing" and len(components) <= 2:
        lengths = [parse_non_negative_length(component) for component in components]
        return {name: [lengths[0], lengths[-1]]}
    if name == "font" and len(components) == 2:
        size, family = components
        return {
            "font-family": keyword("monospace")(family),
            "font-size": parse_non_negative_length(size),
            "font-weight": INITIAL_FONT_WEIGHT,
            "line-height": "normal",
        }
    if len(components) == 1:
        if name == "background":
            name = "background-color"
        elif name == "columns":
            name = "column-count"
        if name in LONGHANDS:
            return {name: LONGHANDS[name](components[0])}
    raise LoweringError("unsupported property or number of components")


def check_css(source: str) -> None:
    """Refuse characters that no supported CSS uses.

    All keywords here are ASCII. The check also keeps `lower()` from folding
    another letter, such as the Kelvin sign, to an ASCII one.
    """
    character = re.search(rf"[^{WHITE_SPACE}!-~]", source)
    if character is not None:
        raise LoweringError(f"unsupported character {character[0]!r} in CSS")


def parse_declarations(source: str) -> Styles:
    """Convert a declaration block to typed longhands; later ones win.

    CSS drops a declaration it can't parse. Here it is an error, because the
    descriptor would otherwise lose it silently.
    """
    check_css(source)
    styles: Styles = {}
    for part in source.split(";"):
        declaration = part.strip(WHITE_SPACE)
        if not declaration:
            continue
        name, colon, value = declaration.partition(":")
        name, value = name.rstrip(WHITE_SPACE), value.lstrip(WHITE_SPACE)
        if not name or not colon or not value:
            raise LoweringError(f"malformed declaration {declaration!r}")
        try:
            styles.update(expand_declaration(name.lower(), value))
        except LoweringError as error:
            raise LoweringError(f"{declaration!r}: {error}") from error
    return styles


# --- Selectors and the cascade ---------------------------------------------


@dataclass(frozen=True)
class Compound:
    """A type selector with at most one child-indexed pseudo-class."""

    tag: str
    child_index: int | None = None

    def matches(self, element: Element) -> bool:
        """Whether `element` has this type and, if given, this 1-based index."""
        if element.tag != self.tag:
            return False
        if self.child_index is None:
            return True
        if element.parent is None:
            return False
        siblings = element.parent.child_elements()
        return siblings.index(element) + 1 == self.child_index


@dataclass(frozen=True)
class Selector:
    """Compound selectors joined by the descendant combinator."""

    compounds: tuple[Compound, ...]

    @property
    def specificity(self) -> tuple[int, int]:
        """Pseudo-class and type selector counts (Selectors 4, section 15).

        There are no ID selectors, so that count is always zero and left out.
        """
        indexed = sum(part.child_index is not None for part in self.compounds)
        return indexed, len(self.compounds)

    def matches(self, element: Element) -> bool:
        """Whether `element` is a subject of this selector."""
        *ancestors, subject = self.compounds
        if not subject.matches(element):
            return False
        candidate = element.parent
        while ancestors and candidate is not None:
            if ancestors[-1].matches(candidate):
                ancestors.pop()
            candidate = candidate.parent
        return not ancestors


@dataclass(frozen=True)
class Rule:
    """A style rule with its declarations already typed."""

    selectors: tuple[Selector, ...]
    declarations: Styles


def is_selectable(tag: str, pseudo_class: str | None) -> bool:
    """Whether a selector for `tag` can be matched against this tool's tree.

    The tree starts at `body`, so it can't answer for `html` or for the position
    of `body` among its siblings.
    """
    if tag == "body":
        return pseudo_class is None
    return any(tag in children for children in CHILD_ELEMENTS.values())


def parse_selector(source: str) -> Selector:
    """Parse type selectors with `:first-child` or `:nth-child(<index>)`."""
    check_css(source)
    compounds = []
    for compound in re.split(rf"[{WHITE_SPACE}]+", source.strip(WHITE_SPACE)):
        match = re.fullmatch(
            r"([a-z][a-z0-9]*)(:first-child|:nth-child\(([0-9]+)\))?", compound.lower()
        )
        if match is None or not is_selectable(match[1], match[2]):
            raise LoweringError(f"unsupported selector {source!r}")
        tag, pseudo_class, index = match.groups()
        if pseudo_class is None:
            compounds.append(Compound(tag))
        else:
            compounds.append(Compound(tag, 1 if index is None else int(index)))
    return Selector(tuple(compounds))


def parse_stylesheet(source: str) -> list[Rule]:
    """Parse a style sheet that holds only style rules."""
    rules = []
    position = 0
    for match in re.finditer(r"([^{}]*)\{([^{}]*)\}", source):
        if match.start() != position:
            break
        position = match.end()
        selectors = tuple(parse_selector(part) for part in match[1].split(","))
        rules.append(Rule(selectors, parse_declarations(match[2])))
    if source[position:].strip(WHITE_SPACE):
        raise LoweringError(f"malformed style sheet at {source[position:][:40]!r}")
    return rules


USER_AGENT_RULES = parse_stylesheet(
    """
    body { display: block; margin: 8px; }
    div, section { display: block; }
    table { display: table; }
    caption { display: table-caption; }
    colgroup { display: table-column-group; }
    col { display: table-column; }
    thead { display: table-header-group; }
    tbody { display: table-row-group; }
    tfoot { display: table-footer-group; }
    tr { display: table-row; }
    td { display: table-cell; }
    table {
      box-sizing: border-box;
      border-spacing: 2px;
      border-collapse: separate;
      text-indent: initial;
    }
    td { padding: 1px; }
    caption { text-align: center; }
    thead, tbody, tfoot { vertical-align: middle; }
    tr, td { vertical-align: inherit; }
    table { border-color: gray; }
    """
)
"""The user-agent rules for the supported elements.

HTML Standard, "Rendering", sections 15.3.2, 15.3.3, 15.3.6 and 15.3.8, except the
last rule, which is from CSS Tables 3, appendix 10.1. The recorded descriptors
keep that colour on the table alone. The specifications have three more rules that
the recorded descriptors leave out:

- a gray or inherited border colour on table parts. `check_native_styles` refuses
  the one case where that would matter, a border style without a colour;
- `unicode-bidi: isolate` on every element here except `body` (HTML Standard,
  section 15.3.5). The native example has no input for it;
- `box-sizing: border-box` on table parts and `break-inside: avoid` on `thead` and
  `tfoot`, which only CSS Tables 3 has.
"""

ROOT_STYLES: Styles = {
    "color": parse_color("black"),
    "font-family": "Times New Roman",
    "font-size": 16,
    "font-weight": INITIAL_FONT_WEIGHT,
    "line-height": "normal",
}
"""Initial values that `body` inherits from the root element.

They are explicit because the native document has no element above its body.
"""


def read_author_rules(head: Element) -> list[Rule]:
    """The rules of the head's `style` elements, each one its own style sheet.

    The head must declare UTF-8 first, because the instrumented copy is written in
    it. Any other `meta`, and any attribute on `style`, could change what a browser
    renders without changing the descriptor.
    """
    elements = head.child_elements()
    first = [(element.tag, element.attributes) for element in elements[:1]]
    if first != [("meta", {"charset": "utf-8"})]:
        raise LoweringError('the head must start with <meta charset="utf-8">')
    rules = []
    for element in elements[1:]:
        if element.tag != "style" or element.attributes:
            raise LoweringError(f"unsupported <{element.tag}> or attribute in the head")
        rules += parse_stylesheet("".join(map(str, element.children)))
    return rules


def inherited_value(name: str, parent_styles: Styles) -> StyleValue:
    """The parent's computed value of a property (CSS Cascade 5, section 7.2).

    Every typed value is already the computed one, except that a border width
    computes to zero when the border style is `none`, which is also its initial
    value, or `hidden` (CSS Backgrounds 3, section 3.3).
    """
    if name.startswith("border-") and name.endswith("-width"):
        style = parent_styles.get(name.removesuffix("width") + "style", "none")
        if style in ("none", "hidden"):
            return 0.0
    if name not in parent_styles:
        raise LoweringError(f"the parent has no typed {name} to inherit")
    return parent_styles[name]


def cascade(element: Element, rules: list[Rule], parent_styles: Styles) -> Styles:
    """The typed values declared for `element`, in CSS Cascade 5 order.

    Origin decides first, then the `style` attribute, then specificity, then order
    of appearance (section 6.1). `inherit` takes the parent's value (section 7).
    """
    matched = []
    for author, sheet in enumerate((USER_AGENT_RULES, rules)):
        for order, rule in enumerate(sheet):
            specificities = [
                selector.specificity
                for selector in rule.selectors
                if selector.matches(element)
            ]
            if specificities:
                priority = (author, max(specificities), order)
                matched.append((priority, rule.declarations))
    matched.sort(key=lambda declared: declared[0])
    styles = dict(ROOT_STYLES) if element.tag == "body" else {}
    for _, declarations in matched:
        styles.update(declarations)
    styles.update(parse_declarations(element.attributes.get("style", "")))
    for name, value in styles.items():
        if value == "inherit":
            styles[name] = inherited_value(name, parent_styles)
    return styles


def check_native_styles(element: Element, styles: Styles) -> None:
    """Refuse values that the native example can't apply as specified."""
    if styles.get("border-collapse") == "separate":
        raise LoweringError("the native example lowers only collapsed tables")
    for side in SIDES:
        if f"border-{side}-style" in styles and f"border-{side}-color" not in styles:
            raise LoweringError(
                f"<{element.tag}> has a {side} border style without a colour"
            )
        width = styles.get(f"border-{side}-width", 0.0)
        if not float(width).is_integer():
            raise LoweringError(
                f"<{element.tag}> has a fractional {side} border width, which the"
                " native example would truncate"
            )


# --- Probe identities, descriptors and instrumented HTML ---------------------

PROBE_ATTRIBUTE = "data-native-probe"

SPAN_LIMITS = {
    ("td", "colspan"): (1, 1000),
    ("td", "rowspan"): (0, 65534),
    ("col", "span"): (1, 1000),
    ("colgroup", "span"): (1, 1000),
}
"""Accepted attributes and their ranges (HTML Standard, "Tables")."""


def assign_probes(body: Element) -> dict[Element, str]:
    """Give every element inside `body` an identity, in document order.

    Parser-inserted elements have their own counter, so an authored element's
    identity doesn't depend on them.
    """
    counts = {AUTHORED: 0, PARSER_INSERTED: 0}
    prefixes = {AUTHORED: "node", PARSER_INSERTED: "implicit"}
    probes = {}
    for element in body.descendants():
        counts[element.origin] += 1
        probes[element] = f"{prefixes[element.origin]}-{counts[element.origin]:04d}"
    return probes


def lower_attributes(element: Element) -> dict[str, str]:
    """The attributes the native example applies, without the `style` attribute."""
    lowered = {}
    for name, value in element.attributes.items():
        if name == "style":
            continue
        if (element.tag, name) not in SPAN_LIMITS:
            raise LoweringError(f"unsupported attribute {name!r} on <{element.tag}>")
        low, high = SPAN_LIMITS[element.tag, name]
        if not re.fullmatch(r"[0-9]+", value) or not low <= int(value) <= high:
            raise LoweringError(f"invalid {name} {value!r}")
        if element.tag == "colgroup" and element.child_elements():
            raise LoweringError("a <colgroup> with a span can't contain a <col>")
        lowered[name] = value
    return lowered


def lower_text(element: Element) -> str:
    """The text the native example gives `element` before its child elements.

    Text that is only white space is left out, as the recorded descriptors do. In a
    table it makes no box (CSS 2.2, section 17.2.1).
    """
    text = ""
    for index, child in enumerate(element.children):
        if isinstance(child, str) and child.strip(WHITE_SPACE):
            if index > 0:
                raise LoweringError(f"text after a child of <{element.tag}>")
            text = child
    return text


def lower_nodes(document: Document, probes: dict[Element, str]) -> list[dict]:
    """Describe `body` and every element inside it, parents first."""
    rules = read_author_rules(document.head)
    names = {document.body: "body", **probes}
    computed: dict[Element, Styles] = {}
    nodes = []
    for element, name in names.items():
        parent = element.parent
        styles = cascade(element, rules, computed[parent] if parent else {})
        check_native_styles(element, styles)
        computed[element] = styles
        nodes.append(
            {
                "attributes": lower_attributes(element),
                "id": name,
                "parent": names[parent] if parent else None,
                "probe": element in probes,
                "source_origin": element.origin,
                "styles": styles,
                "tag": element.tag,
                "text": lower_text(element),
            }
        )
    return nodes


def serialize(element: Element, probes: dict[Element, str]) -> str:
    """Write an element as HTML with every tag explicit and attributes sorted."""
    attributes = dict(element.attributes)
    if element in probes:
        attributes |= {"id": probes[element], PROBE_ATTRIBUTE: "true"}
    start = element.tag
    for name, value in sorted(attributes.items()):
        escaped = html.escape(value, quote=False).replace('"', "&quot;")
        start += f' {name}="{escaped}"'
    if element.tag in VOID_ELEMENTS:
        return f"<{start}>"
    content = ""
    for child in element.children:
        if isinstance(child, Element):
            content += serialize(child, probes)
        elif element.tag == "style":
            content += child
        else:
            content += html.escape(child, quote=False)
    return f"<{start}>{content}</{element.tag}>"


def outline(element: Element) -> tuple:
    """The tree below `element` without probe attributes, for comparison."""
    attributes = {
        name: value
        for name, value in element.attributes.items()
        if name not in ("id", PROBE_ATTRIBUTE)
    }
    children = tuple(
        outline(child) if isinstance(child, Element) else child
        for child in element.children
    )
    return element.tag, attributes, children


def instrument(document: Document, probes: dict[Element, str]) -> str:
    """Write the document with its probe identities, and prove it is the same.

    The result is parsed again. Its element tree, text, styles and identities
    must match the ones it was written from.
    """
    head, body = (serialize(part, probes) for part in (document.head, document.body))
    source = f"<!doctype html><html>{head}{body}</html>"
    reparsed = parse_document(source)
    if any(
        outline(before) != outline(after)
        for before, after in (
            (document.head, reparsed.head),
            (document.body, reparsed.body),
        )
    ):
        raise LoweringError("instrumentation changed the document")
    identities = [node.attributes.get("id") for node in reparsed.body.descendants()]
    if identities != list(probes.values()):
        raise LoweringError("instrumentation lost a probe identity")
    return source


# --- Cases -----------------------------------------------------------------

NEIGHBOR_BASE_STYLES = (
    "body{margin:8px;background:white}"
    "table{border-collapse:collapse;border-spacing:0}"
    "td{width:29px;height:23px;padding:3px;font:16px monospace}"
    "caption{height:13px}"
)
"""The rules every reviewed original starts with."""

TWO_BY_TWO_ROWS = "<tr><td>A</td><td>B</td></tr><tr><td>C</td><td>D</td></tr>"

NEIGHBOR_CASES = {
    # `none` loses to every other border and `hidden` beats every other border.
    "neighbor-none-hidden": (
        "td{border:5px none #173;background:#ddd}td:first-child{border-style:hidden}"
        "tr{border:9px solid #b32}table{border:11px groove #084}",
        f"<table>{TWO_BY_TWO_ROWS}</table>",
    ),
    # The wider border wins on one edge, so joints meet unequal widths.
    "neighbor-unequal-winners": (
        "td{border:1px solid #369}td:nth-child(2){border-left-width:7px}",
        f"<table>{TWO_BY_TWO_ROWS}</table>",
    ),
    # Two equal column-group borders share a joint and differ only in colour.
    "neighbor-column-group-ties": (
        "colgroup{border:5px solid rgba(31,47,83,.6)}"
        "colgroup:nth-child(2){border-color:rgba(97,43,13,.6)}",
        "<table><colgroup><col></colgroup><colgroup><col></colgroup>"
        f"<tbody>{TWO_BY_TWO_ROWS}</tbody></table>",
    ),
    # Neither a zero nor an oversized rowspan leaves its row group.
    "neighbor-rowspan-sections": (
        "td{border:3px solid #369}tbody{border:5px groove #084}",
        '<table><tbody><tr><td rowspan="0">A</td><td>B</td></tr>'
        "<tr><td>C</td></tr></tbody>"
        '<tbody><tr><td rowspan="9">D</td><td>E</td></tr>'
        "<tr><td>F</td></tr></tbody></table>",
    ),
    # An ordinary box paints the same border beside the table.
    "neighbor-ordinary-box": (
        "td{border:5px solid #315b93}"
        "div{width:29px;height:23px;border:5px solid #315b93;margin-top:7px}",
        f"<table>{TWO_BY_TWO_ROWS}</table><div></div>",
    ),
}
"""The style rules and body of each neighbouring case, in fixture order."""

HIT_POINTS = [
    [0, 0],
    [7.5, 7.5],
    [8, 8],
    [8.5, 8.5],
    [9, 9],
    [16, 16],
    [24, 24],
    [40, 40],
    [72, 24],
    [24, 72],
    [100, 24],
    [120, 24],
    [160, 40],
    [208, 40],
    [216, 40],
    [250, 40],
    [100, 100],
    [200, 100],
    [310, 230],
]
"""The viewport points, in CSS pixels, that every case is hit-tested at."""

FIXTURE_SCHEMA_VERSION = 1
PLAN_SCHEMA_VERSION = 1

FIXTURE_SCOPE = {
    "javascript_executed_by_openui": False,
    "must_compare": [
        "pixels",
        "owned_bounds",
        "every_client_rect",
        "hit_targets",
        "scroll_offsets",
        "scroll_metrics",
        "unchanged_frames",
        "callback_mutation_and_restoration",
        "weak_teardown",
    ],
    "open_scope": [
        "internal immutable graph/source-ownership/effect counts require layout/paint"
        " guards; no public introspection API",
        "body Times New Roman and generic monospace resolution must be measured with"
        " pinned fontconfig and font-file hashes",
        "native fractional scroll dimensions and browser integer reflected dimensions"
        " must be reconciled without pixel or geometry tolerance",
        "all original four and focused forty profiles, affected primitive phases, full"
        " census and frozen evidence remain unexecuted",
    ],
    "pixel_target": "Chromium 147.0.7727.50",
    "pixel_tolerance": 0,
    "qualified": False,
    "schema_version": FIXTURE_SCHEMA_VERSION,
}
"""What a comparison against these fixtures must cover, and what is still open."""


@dataclass(frozen=True)
class Case:
    """One case to lower."""

    name: str
    origin: str
    purpose: str
    source: bytes


def digest(data: bytes) -> str:
    """The SHA-256 of `data` in hexadecimal."""
    return hashlib.sha256(data).hexdigest()


def neighbor_source(name: str) -> bytes:
    """The complete HTML of one neighbouring case."""
    styles, body = NEIGHBOR_CASES[name]
    return (
        '<!doctype html><meta charset="utf-8">'
        f"<style>{NEIGHBOR_BASE_STYLES}{styles}</style>{body}\n"
    ).encode()


def load_original_cases(folder: Path) -> list[Case]:
    """Read the reviewed originals, refusing any whose bytes have changed."""
    plan = json.loads((folder / "original" / "guard-plan.json").read_bytes())
    try:
        version = plan["schema_version"]
        entries = [(e["name"], e["sha256"], e["purpose"]) for e in plan["cases"]]
    except (KeyError, TypeError) as error:
        raise LoweringError(f"malformed guard-plan.json: {error!r}") from error
    if not all(isinstance(value, str) for entry in entries for value in entry):
        raise LoweringError("malformed guard-plan.json: a case field isn't text")
    if version != PLAN_SCHEMA_VERSION:
        raise LoweringError(f"unsupported guard-plan.json schema {version!r}")
    cases = []
    for name, reviewed_hash, purpose in entries:
        if not re.fullmatch(r"[a-z0-9]+(?:-[a-z0-9]+)*", name):
            raise LoweringError(f"unsafe case name {name!r}")
        source = (folder / "original" / f"{name}.html").read_bytes()
        if digest(source) != reviewed_hash:
            raise LoweringError(f"original/{name}.html differs from its reviewed hash")
        cases.append(Case(name, "reviewed-original", purpose, source))
    return cases


def lower_case(case: Case) -> tuple[dict, bytes]:
    """The fixture record of one case and its instrumented HTML."""
    try:
        document = parse_document(case.source.decode("utf-8"))
        probes = assign_probes(document.body)
        nodes = lower_nodes(document, probes)
        instrumented = instrument(document, probes).encode()
    except LoweringError as error:
        raise LoweringError(f"{case.name}: {error}") from error
    record = {
        "hit_points": HIT_POINTS,
        "name": case.name,
        "nodes": nodes,
        "oracle": f"oracle/{case.name}.html",
        "oracle_sha256": digest(instrumented),
        "origin": case.origin,
        "original_sha256": digest(case.source),
        "purpose": case.purpose,
        "qualified": False,
        "requires_continuations": any("column-count" in n["styles"] for n in nodes),
    }
    return record, instrumented


def build_outputs(folder: Path) -> dict[str, bytes]:
    """Every generated file, by its path relative to `folder`. Writes nothing."""
    originals = load_original_cases(folder)
    neighbors = [
        Case(
            name,
            "new-native-neighbor",
            f"Neighbor guard: {name}",
            neighbor_source(name),
        )
        for name in NEIGHBOR_CASES
    ]
    cases = originals + neighbors
    if len({case.name for case in cases}) != len(cases):
        raise LoweringError("two cases have the same name")
    outputs = {f"neighbors/{case.name}.html": case.source for case in neighbors}
    records = []
    for case in cases:
        record, instrumented = lower_case(case)
        records.append(record)
        outputs[record["oracle"]] = instrumented
    fixtures = {
        **FIXTURE_SCOPE,
        "cases": records,
        "neighbor_case_count": len(neighbors),
        "original_case_count": len(originals),
    }
    text = json.dumps(fixtures, indent=2, sort_keys=True) + "\n"
    outputs["fixtures.json"] = text.encode()
    return outputs


# --- Command line ----------------------------------------------------------


def first_difference(folder: Path, outputs: dict[str, bytes]) -> str | None:
    """Describe the first file that isn't up to date, and where it differs."""
    for name, expected in outputs.items():
        path = folder / name
        if not path.is_file():
            return f"{name}: missing"
        found = path.read_bytes()
        if found == expected:
            continue
        offset = len(os.path.commonprefix([found, expected]))
        line = expected.count(b"\n", 0, offset) + 1
        column = offset - expected.rfind(b"\n", 0, offset)
        shown = [
            repr(data[offset : offset + 60]) if offset < len(data) else "end of file"
            for data in (found, expected)
        ]
        return (
            f"{name}: line {line}, column {column}:"
            f" found {shown[0]}, expected {shown[1]}"
        )
    return None


def write_outputs(folder: Path, outputs: dict[str, bytes]) -> None:
    """Write every generated file below `folder`."""
    for name, data in outputs.items():
        path = folder / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)


def main(arguments: list[str] | None = None, folder: Path = HERE) -> int:
    """Run the command line on `folder` and return the exit status."""
    parser = argparse.ArgumentParser(
        description="Lower the reviewed collapsed-table cases to native descriptors."
    )
    parser.add_argument(
        "--check",
        action="store_true",
        help="fail if a generated file would change, and write nothing",
    )
    options = parser.parse_args(arguments)
    try:
        outputs = build_outputs(folder)
        if options.check:
            difference = first_difference(folder, outputs)
            if difference is not None:
                print(f"not up to date: {difference}", file=sys.stderr)
                return 1
        else:
            write_outputs(folder, outputs)
    except (OSError, ValueError) as error:
        print(f"error: {error}", file=sys.stderr)
        return 1
    print(f"{'verified' if options.check else 'wrote'} {len(outputs)} files")
    return 0


if __name__ == "__main__":
    sys.exit(main())
