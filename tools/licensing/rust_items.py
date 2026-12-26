"""Which lines of a Rust file are declarations.

A declaration line is part of an attribute (`#[derive(...)]`, also across
lines), an item header (a `fn` signature up to its body, a `struct`, `enum`,
`union`, `trait`, `impl`, `mod` or `type` line, an `extern` block), an enum
variant, a public struct field, or a `const` or `static` declaration whose value is
a single expression without lists on the same line. Attributes count only
when they are built-in ones that carry no code (see ATTRIBUTES). Everything
else is not: lines inside a function body, a `const` initialiser or a macro,
lines with body code after an opening brace, comments, doc and other
attributes, `use` lines, and lines that hold text in string literals or in
comments. The scan is lexical: it follows
comments, strings, characters and brackets, not the full grammar, and it
refuses what it cannot place.
"""

from __future__ import annotations

import re

# String literals on a declaration line may hold fewer letters and digits
# than a substantive line has (see check_provenance.SUBSTANTIVE).
STRING_TEXT_LIMIT = 12
# Attributes that carry no code of their own. Others (doc attributes,
# attribute macros, which may take any tokens) are not declarations.
ATTRIBUTES = frozenset((
    "allow", "cfg", "cfg_attr", "cold", "default", "deny", "derive", "expect", "forbid", "ignore", "inline",
    "must_use", "no_mangle", "non_exhaustive", "repr", "rustfmt", "should_panic", "test", "track_caller", "warn",
))

_ITEM_START = re.compile(
    r"(pub(\s*\([^)]*\))?\s+)?((default|unsafe|async)\s+)*"
    r"(const|static|fn|extern|struct|enum|union|trait|type|impl|mod)\b")
_CHAR = re.compile(r"'(\\u\{[0-9a-fA-F]+\}|\\x[0-9a-fA-F]{2}|\\.|[^\\'])'")
_RAW_STRING = re.compile(r'b?r(#*)"')
_ATTRIBUTE = re.compile(r"#!?\s*\[")
_NAMED_ATTRIBUTE = re.compile(r"#!?\s*\[\s*([A-Za-z_][A-Za-z0-9_:]*)")


def _allowed_attribute(code: str, at: int = 0) -> bool:
    named = _NAMED_ATTRIBUTE.match(code, at)
    return bool(named) and named.group(1) in ATTRIBUTES


_INTERFACE_TOKEN = re.compile(r"\s+|'[A-Za-z_][A-Za-z0-9_]*|[A-Za-z_][A-Za-z0-9_]*|::|->|[:;,()\[\]{}<>&*=!#?+]")
# A Cargo feature named in a `cfg` predicate: `feature = "name"`.
FEATURE = re.compile(r'feature\s*=\s*"([A-Za-z0-9_-]+)"')


def interface_only(line: str, features: frozenset[str] = frozenset()) -> bool:
    """Whether `line` holds only names, keywords, lifetimes and the
    punctuation of declarations: no number, string, character, comment or
    operator. The one string allowed is a `feature = "name"` predicate
    naming one of `features`, the crate's own Cargo features."""
    at = 0
    while at < len(line):
        feature = FEATURE.match(line, at)
        if feature and feature.group(1) in features:
            at = feature.end()
            continue
        token = _INTERFACE_TOKEN.match(line, at)
        if not token:
            return False
        at = token.end()
    return True


def item_kind(header: str) -> str | None:
    """The kind of the item whose header (attributes left out) is `header`."""
    words = re.findall(r'[A-Za-z_][A-Za-z0-9_]*|"', re.sub(r"\bpub\s*\([^)]*\)", " ", header))
    at = 0
    while at < len(words):
        word = words[at]
        following = words[at + 1] if at + 1 < len(words) else ""
        if word in ("pub", "default", "unsafe", "async", '"'):
            at += 1
            continue
        if word == "extern":
            rest = [w for w in words[at + 1:] if w != '"']
            if rest[:1] == ["fn"]:
                return "fn"
            if rest[:1] == ["crate"]:
                return None
            return "extern"
        if word == "const":
            return "fn" if following in ("fn", "unsafe", "async", "extern") else "const"
        if word == "static":
            return "const"
        if word in ("fn", "struct", "enum", "union", "trait", "type", "impl", "mod"):
            return word
        return None
    return None


def _top_level_value(code: str) -> str | None:
    """The text after the first top-level `=` of a declaration, if any."""
    depth = 0
    for at, char in enumerate(code):
        if char in "([{<":
            depth += 1
        elif char in ")]}>" and depth:
            depth -= 1
        elif char == "=" and depth == 0:
            before, after = code[at - 1:at], code[at + 1:at + 2]
            if before in ("=", "!", "<", ">") or after in ("=", ">"):
                continue
            return code[at + 1:]
    return None


def _simple_value(value: str) -> bool:
    """A value on the declaration line: one expression without lists, or the
    opening of an initialiser whose lines follow (and are not declarations)."""
    value = value.strip().rstrip(";").strip()
    head = value[:-1] if value.endswith(("{", "[")) else value
    return bool(value) and not any(char in head for char in ",[{")


def declaration_flags(text: str) -> list[bool]:
    """One flag per line of `text` (as str.splitlines splits it): whether the
    line is a declaration line."""
    flags: list[bool] = []
    block = 0                 # depth of nested block comments
    string: int | None = None  # None, -1 in a plain string, n >= 0 in a raw string with n hashes
    stack = ["items"]         # contexts: items, enum, variant (its fields), fields, body
    header = ""               # code of the current item, variant or field so far
    attribute = 0             # bracket depth inside an attribute
    doc = False               # the attribute is not an allowed one
    brackets = 0              # () and [] depth outside attributes
    for line in text.splitlines():
        hidden_start = block > 0 or string is not None
        context = stack[-1]
        in_attribute, in_doc = attribute > 0, doc
        header_before = header
        code: list[str] = []
        string_text = 0
        comment_text = 0
        body_code = False
        at = 0
        while at < len(line):
            char = line[at]
            if block:
                if line.startswith("/*", at):
                    block, at = block + 1, at + 2
                elif line.startswith("*/", at):
                    block, at = block - 1, at + 2
                else:
                    comment_text += char.isalnum()
                    at += 1
                continue
            if string is not None:
                if string < 0:
                    if char == "\\":
                        at += 2
                        continue
                    if char == '"':
                        string, at = None, at + 1
                        code.append('"')
                        continue
                elif line.startswith('"' + "#" * string, at):
                    at += 1 + string
                    string = None
                    code.append('"')
                    continue
                string_text += char.isalnum()
                at += 1
                continue
            if line.startswith("//", at):
                comment_text += sum(c.isalnum() for c in line[at:])
                break
            if line.startswith("/*", at):
                block, at = 1, at + 2
                continue
            raw = _RAW_STRING.match(line, at)
            if raw and (at == 0 or not (line[at - 1].isalnum() or line[at - 1] == "_")):
                string, at = len(raw.group(1)), raw.end()
                code.append('"')
                continue
            if char == '"':
                feature = attribute and FEATURE.match(line, line.rfind("feature", 0, at)) if "feature" in line[:at] else None
                if feature and feature.end() > at:
                    code.append(line[at:feature.end()])
                    at = feature.end()
                    continue
                string, at = -1, at + 1
                code.append('"')
                continue
            if char == "'":
                literal = _CHAR.match(line, at)
                if literal:
                    code.append("' '")
                    at = literal.end()
                    continue
            if stack[-1] == "body" and not char.isspace() and char != "}":
                body_code = True
            code.append(char)
            if attribute:
                attribute += (char == "[") - (char == "]")
                if not attribute:
                    doc = False
                at += 1
                continue
            if stack[-1] != "body":
                opened = _ATTRIBUTE.match(line, at)
                if opened:
                    attribute, doc = 1, not _allowed_attribute(line, at)
                    code.append(line[at + 1:opened.end()])
                    at = opened.end()
                    continue
            if char in "([":
                brackets += 1
            elif char in ")]":
                brackets = max(0, brackets - 1)
            if char == "{":
                top = stack[-1]
                if top == "body" or brackets:
                    stack.append("body")
                elif top == "enum":
                    stack.append("variant")
                elif top in ("fields", "variant"):
                    stack.append("body")
                else:
                    kind = item_kind(header)
                    stack.append({"enum": "enum", "struct": "fields", "union": "fields", "impl": "items",
                                  "trait": "items", "mod": "items", "extern": "items"}.get(kind or "", "body"))
                header = ""
            elif char == "}":
                if len(stack) > 1:
                    stack.pop()
                if stack[-1] != "body":
                    header = ""
            elif char == ";" and not brackets and stack[-1] == "items":
                header = ""
            elif char == "," and not brackets and stack[-1] in ("enum", "fields", "variant"):
                header = ""
            elif stack[-1] != "body":
                header += char
            at += 1
        text_of_line = "".join(code).strip()
        flags.append(_is_declaration(text_of_line, hidden_start, context, in_attribute, in_doc, header_before,
                                     max(string_text, comment_text), body_code))
    return flags


def _is_declaration(code: str, hidden_start: bool, context: str, in_attribute: bool, in_doc: bool,
                    header_before: str, string_text: int, body_code: bool) -> bool:
    if hidden_start or not code or context == "body" or body_code or string_text >= STRING_TEXT_LIMIT:
        return False
    if in_attribute:
        return not in_doc
    if _ATTRIBUTE.match(code):
        return _allowed_attribute(code)
    if context in ("enum", "variant"):
        return True
    if context == "fields":
        # Public fields only: a private field is not part of an interface.
        return bool(re.match(r"pub\b", header_before.strip() or code))
    if not header_before.strip():
        start = _ITEM_START.match(code)
        if not start:
            return False
        kind = item_kind(code)
        if kind is None:
            return False
        if kind == "const":
            value = _top_level_value(code)
            return value is None or _simple_value(value)
        return True
    kind = item_kind(header_before)
    if kind is None:
        return False
    if kind == "const":
        if _top_level_value(header_before) is not None:
            return False
        value = _top_level_value(code)
        return value is None or _simple_value(value)
    return True
