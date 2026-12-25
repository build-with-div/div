#!/usr/bin/env python3
"""Generate Div tests from WPT's 2D canvas pages (RFC 0005, step 5).

Every page `html/canvas/tools/gentest.py` generated under
`html/canvas/element` that runs on testharness.js becomes one `#[test]` in
`tests/wpt-script/tests/canvas/<group>.rs`. The pages are the generated
files themselves (Amendment 2): macros are already expanded, so nothing
here reads the YAML or reimplements the generator.

- The page's markup is built with `divui` calls, and its inline scripts are
  compiled from the pinned Acorn AST into Rust on `div_wpt_script::runtime`
  with `codegen.Compiler`, the same compiler as the other suites.
- `canvas-tests.js` is compiled the same way, once, into
  `tests/canvas/helper.rs`; its sha256 is pinned in the ledger. Its
  top-level names, and each page's, are global bindings, as on the web, so
  the helper and the page see each other's functions and variables.
- `canvas-tests.css` only lays out the page around the canvas; it is not
  applied (no assertion reads layout), and the ledger says so.
- Chromium's result per page comes from the pinned web tests: its
  `-expected.txt` baseline if it has one (otherwise every subtest passes)
  and the `TestExpectations` lines naming it. This is not a recording.

Each test checks its page's results against
`tests/wpt-script/expected/canvas.tsv`: any change fails, a new pass too.
With `DIV_WPT_SCRIPT_RECORD=DIR` the tests write their results to DIR
instead, and `canvas.py --record DIR` turns them into that file.

Usage:
  canvas.py --wpt-root WPT [--acorn ACORN]   write the tests and the ledger
  canvas.py --wpt-root WPT --check           fail when they are stale
  canvas.py --record DIR                     write expected/canvas.tsv
  canvas.py --summary [DIR]                  counts, from DIR or the tsv
"""

from __future__ import annotations

import argparse
import collections
import json
import os
import re
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import codegen  # noqa: E402
import ledger  # noqa: E402
from codegen import Compiler, Scope, rust_ident, rust_string  # noqa: E402

ROOT = ledger.ROOT
TOOL = ledger.TOOL
SUITE = "html/canvas/element"
HELPER = "html/canvas/resources/canvas-tests.js"
HELPER_CSS = "html/canvas/resources/canvas-tests.css"
TESTS = ROOT / "tests/wpt-script/tests"
OUT = TESTS / "canvas"
LEDGER = ROOT / "tests/wpt-script/ledgers/html--canvas--element.json"
EXPECTED = ROOT / "tests/wpt-script/expected/canvas.tsv"
GENERATED_MARK = "/html/canvas/tools/gentest.py"
CHROMIUM = "147.0.7727.50"
WPT_REVISION = "09d377d9438dc95267369f74a073acd81bdde38f"
# Generated pages with no YAML entry at the pin (Amendment 2, section 4):
# older copies left behind by the generator. Not run.
LEFTOVERS = {
    "html/canvas/element/2d.conformance.requirements.basics.html",
    "html/canvas/element/2d.conformance.requirements.delete.html",
    "html/canvas/element/2d.conformance.requirements.drawings.html",
    "html/canvas/element/2d.conformance.requirements.missingargs.html",
    "html/canvas/element/path-objects/2d.path.roundrect.radius.noarugment.html",
    "html/canvas/element/pixel-manipulation/2d.imageData.object.ctor.size.bounds.html",
}

# The `-manual` pages at the pin (Amendment 2, section 4). Not run.
MANUAL = {
    f"html/canvas/element/{page}" for page in (
        "canvas-host/2d.canvas.host.scaled-manual.html",
        "shadows/2d.shadow.blur.high-manual.html",
        "shadows/2d.shadow.blur.low-manual.html",
        "text/2d.text.draw.fill.basic-manual.html",
        "text/2d.text.draw.fill.maxWidth.large-manual.html",
        "text/2d.text.draw.fill.rtl-manual.html",
        "text/2d.text.draw.kern.consistent-manual.html",
        "text/2d.text.draw.stroke.basic-manual.html",
    )
}


# Resource files a page names: images, fonts, media and small data files,
# written as a quoted or `url(...)` path. Only the manifest (path, size,
# sha256) leaves the runner; never the files.
RESOURCE = re.compile(
    r"""["'(]\s*((?:\.\./|\./|/)?(?:[\w.-]+/)*[\w.-]+"""
    r"""\.(?:png|jpe?g|gif|svg|webp|bmp|ico|avif|ttf|otf|woff2?|ogv|mp4|webm|json|txt))\s*["')]""",
    re.IGNORECASE)
RESOURCE_MANIFEST = ROOT / "tests/wpt-script/expected/canvas-resources.tsv"


# Folders the runner checks out whole: a path under one of them that is not
# a file is absent on the WPT server too (a 404 for the page).
CHECKED_OUT = ("html/canvas/", "images/", "fonts/", "media/", "resources/")


def resources_of(relative: str, text: str, wpt_root: Path) -> list[str]:
    """The WPT paths of the resource files `relative` names, resolved against
    the page's URL: files at the pin, and paths under a checked-out folder
    that are absent (a 404)."""
    found = set()
    page_dir = relative.rsplit("/", 1)[0]
    for match in RESOURCE.finditer(text):
        reference = match.group(1)
        if reference.startswith("/"):
            path = reference.lstrip("/")
        else:
            parts = page_dir.split("/")
            for part in reference.split("/"):
                if part == "..":
                    parts = parts[:-1]
                elif part not in ("", "."):
                    parts.append(part)
            path = "/".join(parts)
        if (wpt_root / path).is_file() or path.startswith(CHECKED_OUT):
            found.add(path)
    return sorted(found)


def generated_pages(wpt_root: Path) -> set[str]:
    """Every gentest.py-generated element page, relative to the WPT root."""
    return {path.relative_to(wpt_root).as_posix()
            for path in (wpt_root / SUITE).rglob("*.html")
            if GENERATED_MARK in path.read_text(encoding="utf-8")}


class CanvasMarkup(codegen.Markup):
    """`codegen.Markup` with the canvas pages' presentation-only parts."""

    def handle_starttag(self, tag, attrs):
        name = tag.split(":")[-1]
        values = dict(attrs)
        if name == "link" and (values.get("href") or "").endswith("/canvas-tests.css"):
            return  # layout around the canvas only; see the module comment
        if name == "body" and set(values) <= {"class"}:
            self.stack.append(None)  # `class="show_output"` styles the page only
            return
        super().handle_starttag(tag, attrs)


def pages(wpt_root: Path) -> tuple[list[str], list[dict]]:
    """The generated testharness pages, and the generated pages not run."""
    run, excluded = [], []
    for path in sorted((wpt_root / SUITE).rglob("*.html")):
        relative = path.relative_to(wpt_root).as_posix()
        text = path.read_text(encoding="utf-8")
        if GENERATED_MARK not in text:
            continue
        if relative in LEFTOVERS:
            excluded.append({"file": relative, "reason": "leftover: no YAML entry at the pin"})
        elif relative.endswith("-manual.html"):
            excluded.append({"file": relative, "reason": "manual: a person judges the output"})
        elif "/resources/testharness.js" not in text:
            excluded.append({"file": relative, "reason": "reftest or reference page (T3f-3)"})
        else:
            run.append(relative)
    return run, excluded


def group_of(relative: str) -> str:
    parts = relative[len(SUITE) + 1:].split("/")
    return parts[0] if len(parts) > 1 else "root"


def module_of(group: str) -> str:
    return re.sub(r"[^0-9a-zA-Z]+", "_", group).strip("_").lower()


def test_name(relative: str, used: set[str]) -> str:
    stem = relative.rsplit("/", 1)[-1].rsplit(".", 1)[0]
    name = re.sub(r"[^0-9a-zA-Z]+", "_", stem).strip("_").lower()
    if not name or name[0].isdigit():
        name = "page_" + name
    base, index = name, 2
    while name in used:
        name, index = f"{base}_{index}", index + 1
    used.add(name)
    return name


FUNCTION_TYPES = ("FunctionDeclaration", "FunctionExpression", "ArrowFunctionExpression")


def simple_default(node) -> bool:
    """A default value whose evaluation has no effect and reads no binding,
    so evaluating it in the body instead of the parameter scope is exact."""
    kind = node["type"]
    if kind == "Literal":
        return "regex" not in node
    if kind == "Identifier":
        return node["name"] == "undefined"
    if kind == "UnaryExpression":
        return node["operator"] in ("-", "+", "!") and simple_default(node["argument"])
    if kind == "ArrayExpression":
        return all(e is not None and simple_default(e) for e in node["elements"])
    if kind == "ObjectExpression":
        return all(p["type"] == "Property" and not p["computed"] and p["kind"] == "init"
                   and not p["method"] and simple_default(p["value"]) for p in node["properties"])
    return False


def lower_defaults(node) -> None:
    """`function f(a, b = 1) {...}` becomes `function f(a, b) { if (b ===
    undefined) b = 1; ...}` when the default is a constant: the parameter is
    then exactly the argument or the constant. Other defaults stay patterns,
    which the compiler reports. Edits the AST in place."""
    if isinstance(node, list):
        for item in node:
            lower_defaults(item)
        return
    if not isinstance(node, dict):
        return
    for value in node.values():
        if isinstance(value, (dict, list)):
            lower_defaults(value)
    if node.get("type") not in codegen.FUNCTIONS:
        return
    params = node["params"]
    if not params or not all(p["type"] == "Identifier" or (
            p["type"] == "AssignmentPattern" and p["left"]["type"] == "Identifier"
            and simple_default(p["right"])) for p in params):
        return
    checks = []
    for index, param in enumerate(params):
        if param["type"] != "AssignmentPattern":
            continue
        name = param["left"]
        params[index] = name
        checks.append({"type": "IfStatement", "test": {
            "type": "BinaryExpression", "operator": "===", "left": dict(name),
            "right": {"type": "Identifier", "name": "undefined"}},
            "consequent": {"type": "ExpressionStatement", "expression": {
                "type": "AssignmentExpression", "operator": "=", "left": dict(name),
                "right": param["right"]}}, "alternate": None})
    if not checks:
        return
    body = node["body"]
    if body["type"] != "BlockStatement":
        body = {"type": "BlockStatement", "body": [{"type": "ReturnStatement", "argument": body}]}
        node["body"] = body
        node["expression"] = False
    # After a directive prologue, so `"use strict"` stays one.
    split = 0
    while split < len(body["body"]) and body["body"][split].get("directive") is not None:
        split += 1
    body["body"][split:split] = checks


def parse(acorn: str, payload: list[dict]) -> dict[str, dict]:
    result = subprocess.run(
        ["node", str(TOOL / "translate.mjs"), acorn, "--ast"], input=json.dumps(payload),
        capture_output=True, text=True, encoding="utf-8", check=True)
    parsed = {record["file"]: record for record in json.loads(result.stdout)}
    for file, record in parsed.items():
        if "parse_error" in record:
            raise SystemExit(f"{file}: {record['parse_error']}")
        lower_defaults(record["programs"])
    return parsed


def awaits(node) -> bool:
    """Whether `node` awaits outside a nested function."""
    if isinstance(node, list):
        return any(awaits(item) for item in node)
    if not isinstance(node, dict):
        return False
    if node.get("type") in codegen.FUNCTIONS:
        return False
    if node.get("type") == "AwaitExpression":
        return True
    return any(awaits(value) for value in node.values() if isinstance(value, (dict, list)))


def jumps(node) -> bool:
    """Whether `node` returns, breaks or continues outside a nested function."""
    if isinstance(node, list):
        return any(jumps(item) for item in node)
    if not isinstance(node, dict):
        return False
    if node.get("type") in codegen.FUNCTIONS:
        return False
    if node.get("type") in ("ReturnStatement", "BreakStatement", "ContinueStatement"):
        return True
    return any(jumps(value) for value in node.values() if isinstance(value, (dict, list)))


class CanvasCompiler(Compiler):
    """`codegen.Compiler` with two exact extensions the canvas pages need.
    They live here so the other suites' generated tests stay as they are.

    - `try { ... } catch (e) { ... }` without `finally`, and without a
      `return`, `break` or `continue` in either block: an exception the
      block throws runs the handler, with `e` an object whose only readable
      member is `name`; an unsupported operation still stops the subtest.
    - Assigning an undeclared name in sloppy mode creates a global binding,
      as on the web (unless the name is one of the runtime's globals).
    """

    def store(self, target, value: str, scope: Scope) -> str:
        if target["type"] == "Identifier" and scope.lookup(target["name"]) is None \
                and not scope.strict:
            return f"rt.set_global({rust_string(target['name'])}, {value})?;"
        return super().store(target, value, scope)

    def statement(self, node, scope: Scope, loop: str | None = None) -> list[str]:
        if node["type"] != "TryStatement":
            return super().statement(node, scope, loop)
        if node.get("finalizer") is not None:
            return [f"return rt.unsupported({rust_string('syntax:finally')});"]
        handler = node.get("handler")
        if handler is None or jumps(node["block"]) or jumps(handler["body"]) or awaits(node):
            return [f"return rt.unsupported({rust_string('syntax:try-control-flow')});"]
        param = handler.get("param")
        if param is not None and param["type"] != "Identifier":
            return [f"return rt.unsupported({rust_string('syntax:catch-pattern')});"]
        name = param["name"] if param is not None else None
        if name is not None and scope.lookup(name) is not None:
            return [f"return rt.unsupported({rust_string('syntax:catch-shadows-binding')});"]
        body = self.statement(node["block"], scope, None)
        if name is not None:
            scope.names[name] = "param"
        try:
            caught = self.statement(handler["body"], scope, None)
        finally:
            if name is not None:
                del scope.names[name]
        if name is not None:
            arm = ["Err(Throw::Error(message)) => {",
                   f"let {rust_ident(name)} = cell(rt.caught(&message));"]
        else:
            arm = ["Err(Throw::Error(_)) => {"]
        return (["match (|| -> Res {"] + body + ["Ok(Value::Undefined)", "})() {",
                 "Ok(_) => {}", "Err(Throw::Unsupported(reason)) => "
                 "return Err(Throw::Unsupported(reason)),"]
                + arm + caught + ["}", "}"])


def globals_of(scope: Scope) -> list[str]:
    """Make the scope's top-level bindings global, as a script's are."""
    return [f"rt.define_global({rust_string(name)}, &{rust_ident(name)});"
            for name in scope.names]


def script_lines(compiler: Compiler, scope: Scope, program: dict) -> list[str]:
    scope.strict = codegen.strict(program["body"])
    functions = [s for s in program["body"] if s["type"] == "FunctionDeclaration"]
    body = compiler.hoisted_functions(scope, functions)
    for statement in program["body"]:
        body += compiler.statement(statement, scope)
    return (["if let Err(thrown) = (|| -> Res {"] + body +
            ["Ok(Value::Undefined)", "})() {", "rt.uncaught(thrown);", "}", "rt.checkpoint();"])


def helper_module(compiler: Compiler, program: dict, sha256: str) -> str:
    scope = Scope(None)
    scope.collect(program["body"], program)
    lines = ["let this_ = Value::Host(Host::Window);"]
    if scope.problem:
        lines.append(f"rt.unsupported_page({rust_string(scope.problem)});")
    else:
        lines += compiler.declarations(scope) + globals_of(scope)
        lines += script_lines(compiler, scope, program)
    out = [HEADER.format(source=f"{HELPER} (sha256 {sha256})"),
           "/// Runs `canvas-tests.js` in the page, as its `<script src>` does.",
           "#[rustfmt::skip]",
           "pub fn install(rt: &Rt) {",
           *codegen.indent(lines, 1),
           "}"]
    return "\n".join(out) + "\n"


def page_lines(relative: str, text: str, programs: list[dict], compiler: Compiler) -> list[str]:
    markup = CanvasMarkup(relative, {HELPER: {}})
    markup.feed(text)
    markup.close()
    if markup.scripts != len(programs):
        raise SystemExit(f"{relative}: {markup.scripts} inline scripts, {len(programs)} parsed")
    page = Scope(None)
    for program in programs:
        page.collect(program["body"], program)
    lines = ["let this_ = Value::Host(Host::Window);"]
    if page.problem:
        return lines + [f"rt.unsupported_page({rust_string(page.problem)});", "return;"]
    lines += compiler.declarations(page) + globals_of(page)
    for event in markup.events:
        kind = event[0]
        if kind == "unsupported":
            return lines + [f"rt.unsupported_page({rust_string(event[1])});", "return;"]
        if kind == "helper":
            lines.append("super::helper::install(rt);")
        elif kind == "style":
            # The text pages load WPT's test fonts with @font-face, which
            # Div's stylesheets reject (fonts register through
            # Document::register_font_face): a missing web feature.
            reason = "web-feature:@font-face" if "@font-face" in event[1] else "markup:<style>"
            return lines + [f"rt.unsupported_page({rust_string(reason)});", "return;"]
        elif kind == "element":
            _, index, tag, attrs, parent = event
            pairs = ", ".join(f"({rust_string(k)}, {rust_string(v)})" for k, v in attrs)
            where = f"Some(&e{parent})" if parent else "None"
            lines.append(f"let e{index} = match rt.element({rust_string(tag)}, &[{pairs}], "
                         f"{where}) {{ Ok(e) => e, Err(error) => {{ "
                         f"rt.unsupported_page(&format!(\"{{error:?}}\")); return; }} }};")
        elif kind == "text":
            _, data, parent = event
            where = f"Some(&e{parent})" if parent else "None"
            lines.append(f"if let Err(error) = rt.text({rust_string(data)}, {where}) {{ "
                         f"rt.unsupported_page(&format!(\"{{error:?}}\")); return; }}")
        else:
            lines += script_lines(compiler, page, programs[event[1]])
    return lines


HEADER = """\
// Generated by tools/wpt_script/canvas.py from WPT {source} at Chromium
// 147.0.7727.50 (09d377d9). Do not edit: regenerate (RFC 0005).
#![allow(unused, unreachable_code, unused_labels, non_snake_case, clippy::all)]

use div_wpt_script::runtime::*;
"""


def test_expectations(web_tests: Path) -> list[tuple[str, str]]:
    """`TestExpectations` lines about the canvas element pages: (path, line)."""
    path = web_tests / "TestExpectations"
    out = []
    for line in path.read_text(encoding="utf-8").splitlines():
        body = line.split("#", 1)[0].strip()
        match = re.search(r"external/wpt/(html/canvas/element/\S*)", body)
        if match:
            out.append((match.group(1), body))
    return out


def generate(wpt_root: Path, acorn: str) -> tuple[dict[Path, str], dict]:
    run, excluded = pages(wpt_root)
    helper_path = wpt_root / HELPER
    helper_sha = ledger.sha256(helper_path)
    payload = [{"file": HELPER, "scripts": [{"source": helper_path.read_text(encoding="utf-8"),
                                             "offset": 0}]}]
    texts = {}
    for relative in run:
        text = (wpt_root / relative).read_text(encoding="utf-8")
        texts[relative] = text
        payload.append({"file": relative,
                        "scripts": ledger.read_page(wpt_root, relative, {HELPER: {
                            "sha256": helper_sha}})["scripts"]})
    parsed = parse(acorn, payload)
    compiler = CanvasCompiler()
    files: dict[Path, str] = {OUT / "helper.rs": helper_module(
        compiler, parsed[HELPER]["programs"][0], helper_sha)}
    web_tests = wpt_root.parents[1]
    expectations = test_expectations(web_tests) if (web_tests / "TestExpectations").is_file() \
        else None
    groups: dict[str, list[str]] = collections.defaultdict(list)
    rows = []
    for relative in run:
        groups[group_of(relative)].append(relative)
    resources: set[str] = set()
    for group in sorted(groups):
        module = module_of(group)
        out = [HEADER.format(source=f"{SUITE}/{group}" if group != "root" else SUITE).rstrip()]
        out = [line for line in out if not line.startswith("#![")]
        used: set[str] = set()
        for relative in groups[group]:
            function = test_name(relative, used)
            lines = page_lines(relative, texts[relative], parsed[relative]["programs"], compiler)
            title = ledger.TITLE.search(texts[relative])
            title = None if title is None else ledger.html.unescape(
                re.sub(r"\s+", " ", title.group(1)).strip())
            out += ["", "#[test]", "#[rustfmt::skip]", f"fn {function}() {{",
                    f"    let rt = Rt::new({'Some(' + rust_string(title) + ')' if title else 'None'});",
                    f"    rt.set_page_path({rust_string(relative)});",
                    "    let result = rt.run_page(|rt| {", *codegen.indent(lines, 2), "    });",
                    f"    expect_canvas({rust_string(relative)}, &result);", "}"]
            row = {"file": relative, "group": group, "test": f"canvas::{module}::{function}",
                   "baseline": ledger.expected_baseline(wpt_root, relative)}
            page_resources = resources_of(relative, texts[relative], wpt_root)
            if page_resources:
                row["resources"] = page_resources
                resources.update(page_resources)
            if "fetch(" in texts[relative]:
                # Read by the harness, for createImageBitmap or a Blob only.
                row["fetch_for_bytes"] = True
            if expectations is not None:
                row["test_expectations"] = [line for path, line in expectations
                                            if relative.startswith(path)]
            rows.append(row)
        files[OUT / f"{module}.rs"] = "\n".join(out) + "\n"
    modules = sorted(module_of(g) for g in groups)
    files[TESTS / "canvas.rs"] = (
        "// Generated by tools/wpt_script/canvas.py: WPT's 2D canvas pages (RFC 0005, step 5).\n"
        "#![allow(unused, unreachable_code, unused_labels, non_snake_case, clippy::all)]\n\n"
        "#[path = \"canvas/helper.rs\"]\nmod helper;\n" +
        "".join(f"#[path = \"canvas/{m}.rs\"]\nmod {m};\n" for m in modules))
    files[RESOURCE_MANIFEST] = "".join(
        f"{path}\t{(wpt_root / path).stat().st_size}\t{ledger.sha256(wpt_root / path)}\n"
        if (wpt_root / path).is_file() else f"{path}\tabsent\t-\n"
        for path in sorted(resources))
    counts = collections.Counter(group_of(r) for r in run)
    data = {
        "suite": SUITE, "chromium": CHROMIUM, "wpt_revision": WPT_REVISION,
        "helper": {"file": HELPER, "sha256": helper_sha},
        "not_applied": {HELPER_CSS: "presentation around the canvas only"},
        "chromium_result": "pinned -expected.txt baselines and TestExpectations; not a recording",
        "counts": {"pages": len(run), "excluded": len(excluded), "groups": dict(sorted(counts.items()))},
        "pages": rows, "excluded": excluded,
    }
    return files, data


# ----- results -----

def read_records(directory: Path) -> list[dict]:
    out = []
    for path in sorted(directory.glob("*.json")):
        record = json.loads(path.read_text(encoding="utf-8"))
        out.append(record)
    return out


def tsv_rows(records: list[dict]) -> list[str]:
    """One line per subtest: page, name, status, reason; a page that ran no
    subtest gets one line with an empty name."""
    lines = []
    for record in sorted(records, key=lambda r: r["page"]):
        page = record["page"]
        if not record["subtests"]:
            reason = record.get("unsupported") or record.get("harness_error") or ""
            status = "UNSUPPORTED" if record.get("unsupported") else "NOSUBTEST"
            lines.append("\t".join([page, "", status, clean(reason)]))
        for subtest in record["subtests"]:
            lines.append("\t".join([page, clean(subtest["name"]), subtest["status"],
                                    clean(subtest.get("message") or "")]))
    return lines


def clean(text: str) -> str:
    return re.sub(r"[\t\r\n]+", " ", text)


def chromium_failures() -> set[tuple[str, str]]:
    """(page, subtest) pairs the pinned Chromium also fails: its
    `-expected.txt` baselines and failing `TestExpectations` lines, as the
    ledger records them. Not a recording of Chrome."""
    failing = set()
    data = json.loads(LEDGER.read_text(encoding="utf-8"))
    for page in data["pages"]:
        for name, status in (page.get("baseline") or {}).items():
            if status != "PASS":
                failing.add((page["file"], name))
        for line in page.get("test_expectations") or []:
            if "Failure" in line and "[ Mac ]" not in line and "[ Win ]" not in line:
                failing.add((page["file"], "*"))
    return failing


def summary(lines: list[str]) -> str:
    pages: dict[str, list[str]] = collections.defaultdict(list)
    subtests = collections.Counter()
    reasons = collections.Counter()
    chromium = chromium_failures()
    for line in lines:
        page, name, status, reason = line.split("\t")
        if status == "FAIL" and ((page, name) in chromium or (page, "*") in chromium):
            status = "FAIL(chromium-too)"
        pages[page].append(status)
        subtests[status] += 1
        if status in ("UNSUPPORTED", "FAIL", "FAIL(chromium-too)", "NOSUBTEST"):
            key = reason.split(":", 2)[:2] if status == "UNSUPPORTED" else [reason[:60]]
            reasons[(status, ":".join(key))] += 1
    passing = sum(1 for s in pages.values() if all(x == "PASS" for x in s))
    out = [f"pages: {len(pages)}, all subtests pass: {passing} ({100 * passing / max(1, len(pages)):.1f}%)",
           "subtests: " + ", ".join(f"{k} {v}" for k, v in subtests.most_common())]
    out += [f"  {count:5d}  {status}  {reason}" for (status, reason), count in reasons.most_common(40)]
    return "\n".join(out)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--wpt-root", type=Path, default=os.environ.get("WPT_SCRIPT_ROOT"))
    parser.add_argument("--acorn", default=os.environ.get("CHROMIUM_ACORN"))
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--record", type=Path)
    parser.add_argument("--summary", nargs="?", const="", default=None)
    parser.add_argument("--yaml-check", action="store_true",
                        help="Amendment 2 point 2: pages against the YAML names (CI only)")
    args = parser.parse_args()
    if args.yaml_check:
        import canvas_yaml
        root = Path(args.wpt_root).resolve()
        failures = canvas_yaml.check(root, generated_pages(root), LEFTOVERS, MANUAL)
        for failure in failures[:60]:
            print(failure, file=sys.stderr)
        if len(failures) > 60:
            print(f"... {len(failures) - 60} more", file=sys.stderr)
        return 1 if failures else 0
    if args.record:
        lines = tsv_rows(read_records(args.record))
        EXPECTED.parent.mkdir(parents=True, exist_ok=True)
        EXPECTED.write_text("".join(line + "\n" for line in lines), encoding="utf-8", newline="\n")
        print(summary(lines))
        return 0
    if args.summary is not None:
        if args.summary == "with-resources":
            lines = EXPECTED.with_name("canvas-with-resources.tsv").read_text(
                encoding="utf-8").splitlines()
        else:
            lines = (tsv_rows(read_records(Path(args.summary))) if args.summary
                     else EXPECTED.read_text(encoding="utf-8").splitlines())
        print(summary(lines))
        return 0
    if not args.wpt_root or not args.acorn:
        raise SystemExit("set --wpt-root/WPT_SCRIPT_ROOT and --acorn/CHROMIUM_ACORN")
    if ledger.sha256(Path(args.acorn)) != ledger.ACORN_SHA256:
        raise SystemExit(f"{args.acorn} is not the pinned acorn@8.14.0")
    files, data = generate(args.wpt_root.resolve(), args.acorn)
    files[LEDGER] = json.dumps(data, indent=1, ensure_ascii=False) + "\n"
    stale = False
    for path, text in sorted(files.items()):
        if args.check:
            if not path.is_file() or path.read_text(encoding="utf-8") != text:
                print(f"{path.relative_to(ROOT)} is stale", file=sys.stderr)
                stale = True
        else:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text, encoding="utf-8", newline="\n")
    print(json.dumps(data["counts"], indent=1))
    return 1 if stale else 0


if __name__ == "__main__":
    sys.exit(main())
