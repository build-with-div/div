"""Read back what a PDF from Chromium's `Page.printToPDF` shows.

For each page: its size, the filled rectangles in painting order, the runs of
text with the place of their first baseline point, and the links. Everything is in CSS
pixels from the page's top left corner. It understands what the pages of
`capture_print_oracle.py` need, and stops at anything else that would change
the picture: a rectangle that is turned, a clip that is not a rectangle, a
path that is filled. The format is that of ISO 32000-1.
"""
from __future__ import annotations

import re
import zlib

POINTS_PER_PIXEL = 0.75
WHITE_SPACE = b"\0\t\n\f\r "
DELIMITERS = b"()<>[]{}/%"


class Name(str):
    pass


class Reference(int):
    pass


class Operator(str):
    pass


class Lexer:
    def __init__(self, data: bytes, at: int = 0):
        self.data, self.at = data, at

    def skip(self) -> None:
        while self.at < len(self.data):
            byte = self.data[self.at : self.at + 1]
            if byte in (b"%",):
                self.at = self.data.find(b"\n", self.at)
                if self.at < 0:
                    self.at = len(self.data)
            elif byte in [bytes([one]) for one in WHITE_SPACE]:
                self.at += 1
            else:
                return

    def value(self):
        """The next object or operator, or `None` at the end."""
        self.skip()
        data, at = self.data, self.at
        if at >= len(data):
            return None
        if data.startswith(b"<<", at):
            self.at += 2
            return self.dictionary()
        if data[at : at + 1] == b"<":
            end = data.index(b">", at)
            self.at = end + 1
            digits = re.sub(rb"\s", b"", data[at + 1 : end])
            return bytes.fromhex((digits + b"0" * (len(digits) % 2)).decode())
        if data[at : at + 1] == b"(":
            return self.string()
        if data[at : at + 1] == b"[":
            self.at += 1
            out = []
            while True:
                self.skip()
                if self.data[self.at : self.at + 1] == b"]":
                    self.at += 1
                    return self.references(out)
                out.append(self.value())
        start = at + 1 if data[at : at + 1] == b"/" else at
        end = start
        while end < len(data) and data[end] not in WHITE_SPACE + DELIMITERS:
            end += 1
        if end == at:
            raise SystemExit(f"unexpected byte {data[at:at + 20]!r}")
        self.at = end
        word = data[start:end].decode("latin-1")
        if start != at:
            return Name(re.sub(r"#(..)", lambda one: chr(int(one[1], 16)), word))
        if re.fullmatch(r"[+-]?(\d+\.?\d*|\.\d+)", word):
            return float(word) if "." in word else int(word)
        return {"true": True, "false": False}.get(word, Operator(word))

    def string(self) -> bytes:
        out, depth = bytearray(), 0
        escapes = {b"n": b"\n", b"r": b"\r", b"t": b"\t", b"b": b"\b", b"f": b"\f"}
        while True:
            byte = self.data[self.at : self.at + 1]
            self.at += 1
            if byte == b"\\":
                octal = re.match(rb"[0-7]{1,3}", self.data[self.at : self.at + 3])
                if octal:
                    out.append(int(octal[0], 8) & 255)
                    self.at += len(octal[0])
                else:
                    byte = self.data[self.at : self.at + 1]
                    out += escapes.get(byte, byte)
                    self.at += 1
                continue
            depth += (byte == b"(") - (byte == b")")
            if depth == 0:
                return bytes(out)
            if not (byte == b"(" and depth == 1):
                out += byte

    def dictionary(self) -> dict:
        items = []
        while True:
            self.skip()
            if self.data.startswith(b">>", self.at):
                self.at += 2
                break
            items.append(self.value())
        items = self.references(items)
        return dict(zip(items[::2], items[1::2]))

    @staticmethod
    def references(items: list) -> list:
        out = []
        for item in items:
            if item == "R" and isinstance(item, Operator):
                out.pop()
                out[-1] = Reference(out[-1])
            else:
                out.append(item)
        return out


class Pdf:
    def __init__(self, data: bytes):
        self.objects, self.streams = {}, {}
        for match in re.finditer(rb"(?:^|\n)(\d+) 0 obj\s", data):
            number = int(match[1])
            lexer = Lexer(data, match.end())
            self.objects[number] = lexer.value()
            lexer.skip()
            if data.startswith(b"stream", lexer.at):
                start = data.index(b"\n", lexer.at) + 1
                self.streams[number] = (start, data)

    def get(self, value):
        while isinstance(value, Reference):
            value = self.objects[int(value)]
        return value

    def stream(self, reference: Reference) -> bytes:
        head = self.objects[int(reference)]
        start, data = self.streams[int(reference)]
        body = data[start : start + self.get(head["Length"])]
        kind = self.get(head.get("Filter"))
        if kind in ("FlateDecode", ["FlateDecode"]):
            return zlib.decompress(body)
        if kind is None:
            return body
        raise SystemExit(f"stream with {kind}")

    def pages(self) -> list[dict]:
        catalog = next(
            one for one in self.objects.values()
            if isinstance(one, dict) and one.get("Type") == "Catalog"
        )

        def walk(number: int, inherited: dict):
            node = {**inherited, **self.get(number)}
            if node["Type"] == "Page":
                yield {**node, "Number": number}
                return
            kept = {key: node[key] for key in ("MediaBox", "Resources") if key in node}
            for kid in self.get(node["Kids"]):
                yield from walk(kid, kept)

        return list(walk(catalog["Pages"], {}))

    def destinations(self) -> dict:
        """The places in the document that have a name."""
        catalog = next(
            one for one in self.objects.values()
            if isinstance(one, dict) and one.get("Type") == "Catalog"
        )
        named = dict(self.get(catalog.get("Dests", {})))
        nodes = [self.get(self.get(catalog.get("Names", {})).get("Dests", {}))]
        while nodes:
            node = nodes.pop()
            nodes += [self.get(kid) for kid in self.get(node.get("Kids", []))]
            pairs = self.get(node.get("Names", []))
            named.update(zip(pairs[::2], pairs[1::2]))
        plain = lambda name: name.decode("latin-1") if isinstance(name, bytes) else str(name)  # noqa: E731
        return {plain(name): self.get(value) for name, value in named.items()}


def product(a, b):
    return (
        a[0] * b[0] + a[1] * b[2], a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2], a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4], a[4] * b[1] + a[5] * b[3] + b[5],
    )


def place(matrix, x, y):
    return (
        x * matrix[0] + y * matrix[2] + matrix[4],
        x * matrix[1] + y * matrix[3] + matrix[5],
    )


def cut(a, b):
    left, top = max(a[0], b[0]), max(a[1], b[1])
    return left, top, max(left, min(a[2], b[2])), max(top, min(a[3], b[3]))


def rectangles(path: list) -> list:
    """The rectangles of a path, with `None` for what is another shape."""
    found, corners = [], []
    for part in [*path, ("m", None)]:
        if part is None or len(part) == 4:
            found.append(part)
        elif part[0] == "l":
            corners.append(part[1])
        elif part[0] == "m":
            if len(corners) > 1:
                if corners[-1] == corners[0]:
                    corners.pop()
                xs, ys = ({point[axis] for point in corners} for axis in (0, 1))
                sides = zip(corners, corners[1:] + corners[:1])
                is_box = len(corners) == 4 and len(xs) == len(ys) == 2 and all(
                    (one[0] == two[0]) != (one[1] == two[1]) for one, two in sides)
                found.append((min(xs), min(ys), max(xs), max(ys)) if is_box else None)
            corners = [part[1]]
    return found


def ring(outer: tuple, inner: tuple) -> list:
    """What is between two rectangles, one in the other, as four."""
    if outer[0] > inner[0]:
        outer, inner = inner, outer
    if not (outer[0] <= inner[0] and outer[1] <= inner[1] and outer[2] >= inner[2] and outer[3] >= inner[3]):
        raise SystemExit("two rectangles that overlap")
    return [
        (outer[0], outer[1], outer[2], inner[1]), (outer[0], inner[3], outer[2], outer[3]),
        (outer[0], inner[1], inner[0], inner[3]), (inner[2], inner[1], outer[2], inner[3]),
    ]


class Page:
    def __init__(self, pdf: Pdf, page: dict):
        self.pdf, self.page = pdf, page
        left, bottom, right, top = pdf.get(page["MediaBox"])
        if (left, bottom) != (0, 0):
            raise SystemExit("a page that does not start at 0, 0")
        self.size = (right / POINTS_PER_PIXEL, top / POINTS_PER_PIXEL)
        scale = 1 / POINTS_PER_PIXEL
        self.rects, self.texts = [], []
        contents = page["Contents"]
        parts = contents if isinstance(contents, list) else [contents]
        content = b"\n".join(pdf.stream(part) for part in parts)
        self.run(
            content, pdf.get(page["Resources"]),
            {"matrix": (scale, 0, 0, -scale, 0, self.size[1]),
             "clip": (0, 0, *self.size), "fill": (0, 0, 0), "stroke": (0, 0, 0),
             "line": 1, "alpha": 1, "font": None},
        )

    def links(self, pages: list[dict]) -> list:
        """The page's links: where each one is, and what it goes to: an address,
        the number of a page and how far down on it, or `None` for a place that
        is not in the file."""
        pdf, height, out = self.pdf, self.size[1], []
        plain = lambda name: name.decode("latin-1") if isinstance(name, bytes) else str(name)  # noqa: E731
        for one in pdf.get(self.page.get("Annots", [])):
            one = pdf.get(one)
            if one.get("Subtype") != "Link":
                raise SystemExit(f"an annotation of type {one.get('Subtype')}")
            left, bottom, right, top = (side / POINTS_PER_PIXEL for side in pdf.get(one["Rect"]))
            action = pdf.get(one.get("A", {}))
            goal = one.get("Dest", action.get("D"))
            if "URI" in action:
                target = plain(action["URI"])
            else:
                if not isinstance(goal, list):
                    goal = pdf.destinations().get(plain(goal))
                goal = goal["D"] if isinstance(goal, dict) else goal
                target = None
                if goal:
                    at = next(at for at, page in enumerate(pages) if page["Number"] == goal[0])
                    size = pdf.get(pages[at]["MediaBox"])
                    target = [at + 1, round((size[3] - goal[3]) / POINTS_PER_PIXEL, 2)]
            out.append((left, height - top, right - left, top - bottom, target))
        return out

    def box(self, matrix, rect):
        if abs(matrix[1]) + abs(matrix[2]) > 1e-9 and abs(matrix[0]) + abs(matrix[3]) > 1e-9:
            raise SystemExit("a turned rectangle")
        x, y, width, height = rect
        a, b = place(matrix, x, y), place(matrix, x + width, y + height)
        return min(a[0], b[0]), min(a[1], b[1]), max(a[0], b[0]), max(a[1], b[1])

    def frame(self, rect, state: dict) -> None:
        """A rectangle drawn with a line: four filled ones."""
        half = state["line"] * abs(state["matrix"][0] or state["matrix"][1]) / 2
        left, top, right, bottom = rect
        for side in (
            (left - half, top - half, right + half, top + half),
            (left - half, bottom - half, right + half, bottom + half),
            (left - half, top + half, left + half, bottom - half),
            (right - half, top + half, right + half, bottom - half),
        ):
            self.rects.append((cut(state["clip"], side), state["stroke"]))

    def run(self, content: bytes, resources: dict, state: dict) -> None:
        pdf, lexer = self.pdf, Lexer(content)
        stack, operands, path, clips = [], [], [], False
        text_matrix = line_matrix = (1, 0, 0, 1, 0, 0)
        while (value := lexer.value()) is not None:
            if not isinstance(value, Operator):
                operands.append(value)
                continue
            if value == "q":
                stack.append(dict(state))
            elif value == "Q":
                state = stack.pop()
            elif value == "cm":
                state["matrix"] = product(operands, state["matrix"])
            elif value == "re":
                path.append(self.box(state["matrix"], operands))
            elif value in ("m", "l"):
                path.append((value, place(state["matrix"], *operands)))
            elif value == "h":
                path.append((value, None))
            elif value in ("c", "v", "y"):
                path.append(None)
            elif value in ("W", "W*"):
                clips = True
            elif value in ("n", "f", "f*", "F", "S", "s", "B", "b", "B*", "b*"):
                path = rectangles(path)
                if clips:
                    if len(path) != 1 or path[0] is None:
                        raise SystemExit("a clip that is not one rectangle")
                    state["clip"] = cut(state["clip"], path[0])
                if value == "S" and len(path) == 1 and path[0] is not None:
                    self.frame(path[0], state)
                elif value != "n":
                    if value[0] not in "fF" or None in path:
                        raise SystemExit(f"a painted path: {value}")
                    if state["alpha"] != 1:
                        raise SystemExit("a transparent rectangle")
                    if value == "f*" and len(path) == 2:
                        path = ring(*path)
                    self.rects += [
                        (cut(state["clip"], rect), state["fill"]) for rect in path
                    ]
                path, clips = [], False
            elif value == "w":
                state["line"] = operands[0]
            elif value in ("RG", "G"):
                state["stroke"] = tuple(round(one * 255) for one in operands * (3 // len(operands)))
            elif value == "rg":
                state["fill"] = tuple(round(one * 255) for one in operands)
            elif value == "g":
                state["fill"] = (round(operands[0] * 255),) * 3
            elif value == "gs":
                graphics = pdf.get(pdf.get(resources["ExtGState"])[operands[0]])
                state["alpha"] = graphics.get("ca", state["alpha"])
                state["line"] = graphics.get("LW", state["line"])
            elif value == "Do":
                reference = pdf.get(resources["XObject"])[operands[0]]
                form = pdf.get(reference)
                if form["Subtype"] != "Form":
                    raise SystemExit("an image")
                inner = dict(state)
                inner["matrix"] = product(
                    pdf.get(form.get("Matrix", [1, 0, 0, 1, 0, 0])), state["matrix"]
                )
                self.run(pdf.stream(reference), pdf.get(form.get("Resources", resources)), inner)
            elif value == "BT":
                text_matrix = line_matrix = (1, 0, 0, 1, 0, 0)
            elif value == "Tm":
                text_matrix = line_matrix = tuple(operands)
            elif value == "Td":
                text_matrix = line_matrix = product((1, 0, 0, 1, *operands), line_matrix)
            elif value == "Tf":
                state["font"] = (pdf.get(pdf.get(resources["Font"])[operands[0]]), operands[1])
            elif value in ("Tj", "TJ"):
                text_matrix = self.text(operands[0], text_matrix, state)
            elif value in ("BI", "sh", "'", '"', "T*", "Tz", "Ts", "Tw"):
                raise SystemExit(f"operator {value}")
            operands = []

    def text(self, shown, matrix, state: dict):
        font, size = state["font"]
        if font["Subtype"] != "Type0":
            raise SystemExit(f"a font of type {font['Subtype']}")
        characters = to_unicode(self.pdf.stream(font["ToUnicode"]))
        descendant = self.pdf.get(self.pdf.get(font["DescendantFonts"])[0])
        advances = widths(self.pdf.get(descendant.get("W", [])), self.pdf)
        default = descendant.get("DW", 1000)
        for part in shown if isinstance(shown, list) else [shown]:
            if not isinstance(part, bytes):
                matrix = product((1, 0, 0, 1, -part / 1000 * size, 0), matrix)
                continue
            for at in range(0, len(part), 2):
                glyph = int.from_bytes(part[at : at + 2], "big")
                full = product(matrix, state["matrix"])
                x, y = place(full, 0, 0)
                em = place(full, size, 0)[0] - x
                self.texts.append(
                    (characters.get(glyph, "\ufffd"), x, y, em, state["fill"], state["clip"],
                     len(self.rects))
                )
                advance = advances.get(glyph, default) / 1000 * size
                matrix = product((1, 0, 0, 1, advance, 0), matrix)
        return matrix


def to_unicode(data: bytes) -> dict[int, str]:
    text, out = data.decode("latin-1"), {}

    def character(digits: str) -> str:
        return bytes.fromhex(digits).decode("utf-16-be")

    for block in re.findall(r"beginbfchar(.*?)endbfchar", text, re.S):
        for glyph, value in re.findall(r"<(\w+)>\s*<(\w+)>", block):
            out[int(glyph, 16)] = character(value)
    for block in re.findall(r"beginbfrange(.*?)endbfrange", text, re.S):
        for first, last, value in re.findall(r"<(\w+)>\s*<(\w+)>\s*<(\w+)>", block):
            for index in range(int(last, 16) - int(first, 16) + 1):
                out[int(first, 16) + index] = chr(ord(character(value)) + index)
    return out


def widths(entries: list, pdf: Pdf) -> dict[int, float]:
    out, at = {}, 0
    while at < len(entries):
        second = pdf.get(entries[at + 1])
        if isinstance(second, list):
            for index, width in enumerate(second):
                out[entries[at] + index] = width
            at += 2
        else:
            for glyph in range(entries[at], second + 1):
                out[glyph] = entries[at + 2]
            at += 3
    return out
