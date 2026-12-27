#!/usr/bin/env python3
"""Record how pinned Chromium 147 styles shadcn/ui's controls in each state.

The markup is what shadcn/ui's Button, Badge, Label, Input, Textarea,
Checkbox, Switch, Radio Group and Select trigger render (the class lists of
`tests/fidelity/components/reference/shadcn/ui`), under the compiled sheet of
the reference pages. That sheet holds only the utilities its pages use, so
`EXTRA` writes the others out; the capture fails if a class has no rule in
either.

Each case is one page: a control in one state, in the light or the dark
theme, 800 or 600 px wide. It records the computed values in `PROPERTIES` and
the border box of every element with an id, and the colors of a field's
`::placeholder` and `::selection`. `hover` moves a real mouse there,
`focus` focuses the element before any mouse press, so `:focus-visible`
matches. Transitions are off: a page shows where they end.

Linux, headless, device scale 1. The capture runs twice and both must match.
"""

from __future__ import annotations

import argparse
import html
import importlib.util
import json
from pathlib import Path
import re
import tempfile

ROOT = Path(__file__).resolve().parents[2]
UI = ROOT / "tests/fidelity/components/reference/shadcn/ui"
SHEET = ROOT / "tests/fidelity/components/reference/pages/reference.css"
SHEET_ORACLE = ROOT / "tools/qualification/capture_ua_sheet_oracle.py"
OUTPUT = ROOT / "tests/fidelity/fixtures/component-states-v1/chromium-linux.json"
HEIGHT = 300
PROPERTIES = [
    "background-color", "border-top-color", "border-top-width", "box-shadow", "color", "cursor",
    "font-size", "height", "line-height", "opacity", "padding-left", "padding-right", "padding-top",
    "pointer-events", "text-decoration-line", "width", "column-gap", "flex-shrink", "outline-style",
    "outline-width", "outline-color",
]

# Tailwind utilities that `reference.css` lacks, one rule each, as Tailwind
# documents them. They join its `utilities` layer, after its rules.
EXTRA = r"""
@layer utilities {
  .size-3 { width: calc(var(--spacing) * 3); height: calc(var(--spacing) * 3) }
  .size-5 { width: calc(var(--spacing) * 5); height: calc(var(--spacing) * 5) }
  .size-6 { width: calc(var(--spacing) * 6); height: calc(var(--spacing) * 6) }
  .size-8 { width: calc(var(--spacing) * 8); height: calc(var(--spacing) * 8) }
  .size-9 { width: calc(var(--spacing) * 9); height: calc(var(--spacing) * 9) }
  .size-10 { width: calc(var(--spacing) * 10); height: calc(var(--spacing) * 10) }
  .min-h-16 { min-height: calc(var(--spacing) * 16) }
  .field-sizing-content { field-sizing: content }
  .aspect-square { aspect-ratio: 1 / 1 }
  .rounded-full { border-radius: calc(infinity * 1px) }
  .text-primary { color: var(--primary) }
  .grid { display: grid }
  .gap-3 { gap: calc(var(--spacing) * 3) }
  .leading-snug { line-height: 1.375 }
  .justify-between { justify-content: space-between }
  .data-\[placeholder\]\:text-muted-foreground[data-placeholder] { color: var(--muted-foreground) }
  .data-\[size\=default\]\:h-9[data-size="default"] { height: calc(var(--spacing) * 9) }
  .data-\[size\=sm\]\:h-8[data-size="sm"] { height: calc(var(--spacing) * 8) }
  :is(:where(.group\/field)[data-disabled="true"] .group-data-\[disabled\=true\]\/field\:opacity-50) { opacity: 50% }
  .has-\[\>svg\]\:px-1\.5:has(>svg) { padding-inline: calc(var(--spacing) * 1.5) }
  .has-\[\>svg\]\:px-2\.5:has(>svg) { padding-inline: calc(var(--spacing) * 2.5) }
  .has-\[\>svg\]\:px-3:has(>svg) { padding-inline: calc(var(--spacing) * 3) }
  .has-\[\>svg\]\:px-4:has(>svg) { padding-inline: calc(var(--spacing) * 4) }
  .\[\&\>svg\]\:pointer-events-none>svg { pointer-events: none }
  .\[\&\>svg\]\:size-3>svg { width: calc(var(--spacing) * 3); height: calc(var(--spacing) * 3) }
  .\[\&_svg\]\:pointer-events-none svg { pointer-events: none }
  .\[\&_svg\]\:shrink-0 svg { flex-shrink: 0 }
  .\[\&_svg\:not\(\[class\*\=\'size-\'\]\)\]\:size-3 svg:not([class*='size-']) {
    width: calc(var(--spacing) * 3); height: calc(var(--spacing) * 3) }
  .\[\&_svg\:not\(\[class\*\=\'size-\'\]\)\]\:size-4 svg:not([class*='size-']) {
    width: calc(var(--spacing) * 4); height: calc(var(--spacing) * 4) }
  .\[\&_svg\:not\(\[class\*\=\'text-\'\]\)\]\:text-muted-foreground svg:not([class*='text-']) {
    color: var(--muted-foreground) }
  @media (hover: hover) {
    a.\[a\&\]\:hover\:bg-accent:hover { background-color: var(--accent) }
    a.\[a\&\]\:hover\:text-accent-foreground:hover { color: var(--accent-foreground) }
    a.\[a\&\]\:hover\:underline:hover { text-decoration-line: underline }
    a.\[a\&\]\:hover\:bg-primary\/90:hover {
      background-color: color-mix(in oklab, var(--primary) 90%, transparent) }
    a.\[a\&\]\:hover\:bg-secondary\/90:hover {
      background-color: color-mix(in oklab, var(--secondary) 90%, transparent) }
    a.\[a\&\]\:hover\:bg-destructive\/90:hover {
      background-color: color-mix(in oklab, var(--destructive) 90%, transparent) }
  }
}
*, ::before, ::after { transition: none !important }
"""
# Names for other rules to look for, with no declarations of their own, and the
# select's rules for a `data-slot="select-value"` child, which no page has.
MARKERS = re.compile(r"^(peer|group)(/[a-z-]+)?$|^light$|^lucide$|^\*:data-\[slot=select-value\]:")

SVG = ('<svg id="{id}" xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" '
       'fill="none" stroke="currentColor" stroke-width="2" class="{cls}"><path d="M20 6 9 17l-5-5"/></svg>')


def source(name: str) -> str:
    return (UI / f"{name}.tsx").read_text(encoding="utf-8")


def variants(name: str) -> tuple[str, dict[str, dict[str, str]]]:
    """The base classes and each variant's classes of a file's first `cva`."""
    text = source(name)
    start = text.index("cva(")
    body = text[start:text.index("defaultVariants", start)]
    base = re.search(r'"([^"]+)"', body).group(1)
    groups: dict[str, dict[str, str]] = {}
    for group in ("variant", "size"):
        at = body.find(f"      {group}: {{")
        if at >= 0:
            block = body[at:body.index("\n      },", at)]
            groups[group] = {key.strip('"'): value for key, value in
                             re.findall(r'^        ("?[\w-]+"?):\s+"([^"]*)"', block, re.M)}
    return base, groups


def classes(name: str, slot: str) -> str:
    """The class strings of the element with `data-slot` `slot`."""
    text = source(name)
    at = text.index(f'data-slot="{slot}"')
    block = text[text.index("className={cn(", at):]
    return " ".join(re.findall(r'^\s+"([^"]+)",?$', block[:block.index("className\n")], re.M))


GROUPS = [
    (r"(gap|rounded|h|px|py|size)-.*", r"\1"), (r"text-(xs|sm|base)", "font-size"), (r"text-.*", "text-color"),
    (r"leading-.*", "leading"),
    (r"border-[a-z].*", "border-color"), (r"ring-\[.*", "ring-width"), (r"ring-.*", "ring-color"), (r"bg-.*", "bg"),
]


def merged(*parts: str) -> str:
    """The class list `cn` makes of `parts`: of two utilities that set the same
    thing under the same variants, only the last stays."""
    kept: dict[tuple[str, str], str] = {}
    for name in " ".join(parts).split():
        split = re.fullmatch(r"((?:(?:\[[^\]]*(?:\[[^\]]*\][^\]]*)*\]|[^\[\]:])+:)*)(.*)", name)
        utility = split.group(2)
        group = next((re.sub(f"^{pattern}$", to, utility) for pattern, to in GROUPS
                      if re.fullmatch(pattern, utility)), utility)
        kept.pop((split.group(1), group), None)
        kept[split.group(1), group] = name
    return " ".join(kept.values())


def check_merge() -> None:
    """`merged` gives the class lists of the generated reference pages."""
    for control, name, variant, size in [
        *(("button", f"button-{v}", v, "default") for v in ("default", "destructive", "outline", "secondary", "ghost", "link")),
        *(("button", f"button-size-{s}", "default", s) for s in ("xs", "sm", "lg")),
        *(("badge", f"badge-{v}", v, None) for v in ("default", "secondary", "destructive", "outline", "ghost", "link")),
    ]:
        page = (SHEET.parent / f"{name}-light.html").read_text(encoding="utf-8")
        expected = html.unescape(re.search(rf'data-slot="{control}"[^>]* class="([^"]*)"', page).group(1))
        base, groups = variants(control)
        got = merged(base, groups["variant"][variant], groups["size"][size] if size else "")
        if sorted(got.split()) != sorted(expected.split()):
            raise SystemExit(f"{name}: {set(got.split()) ^ set(expected.split())}")


def attributes(states: set[str]) -> str:
    return "".join([" disabled" if "disabled" in states else "",
                    ' aria-invalid="true"' if "invalid" in states else ""])


def all_cases() -> dict[str, dict]:
    cases: dict[str, dict] = {}

    def add(name: str, body: str, width: int = 800, states: set[str] = frozenset()) -> None:
        for theme in ("light", "dark"):
            cases[f"{name}-{theme}" + ("" if width == 800 else f"-{width}")] = {
                "html": body, "theme": theme, "width": width,
                **({"state": state} if (state := next((s for s in ("hover", "focus") if s in states), None)) else {})}

    state_sets = [set(), {"disabled"}, {"invalid"}, {"hover"}, {"focus"}, {"focus", "invalid"}]
    label = lambda states: "-".join(sorted(states)) or "plain"

    base, groups = variants("button")
    for variant, extra in groups["variant"].items():
        for states in state_sets:
            add(f"button-{variant}-{label(states)}",
                f'<button id="target" class="{html.escape(merged(base, extra, groups["size"]["default"]))}"'
                f'{attributes(states)}>Save</button>', states=states)
    look = groups["variant"]["outline"]
    for size, extra in groups["size"].items():
        cls = html.escape(merged(base, look, extra))
        icon = SVG.format(id="icon", cls="lucide")
        for content, children in {
            "text": "Save",
            "icon": icon,
            "icon-text": f"{icon}Save",
            "nested": f"<span>{icon}</span>",
            "sized": SVG.format(id="icon", cls="lucide size-5"),
        }.items():
            add(f"button-size-{size}-{content}", f'<button id="target" class="{cls}">{children}</button>')

    base, groups = variants("badge")
    for variant, extra in groups["variant"].items():
        cls = html.escape(merged(base, extra))
        add(f"badge-{variant}-span", f'<span id="target" class="{cls}">New</span>')
        add(f"badge-{variant}-span-hover", f'<span id="target" class="{cls}">New</span>', states={"hover"})
        for states in state_sets:
            if "disabled" not in states:
                add(f"badge-{variant}-a-{label(states)}",
                    f'<a id="target" href="#x" class="{cls}"{attributes(states)}>New</a>', states=states)
    icon = SVG.format(id="icon", cls="lucide")
    add("badge-default-icon", f'<span id="target" class="{html.escape(merged(base, groups["variant"]["default"]))}">'
        f'{icon}New</span>')

    controls = {
        "checkbox": '<button type="button" role="checkbox" data-state="{state}" id="target" class="{cls}"{attrs}></button>',
        "switch": '<button type="button" role="switch" data-state="{state}" data-size="default" id="target" '
                  'class="{cls}"{attrs}></button>',
        "radio-group": '<button type="button" role="radio" data-state="{state}" id="target" class="{cls}"{attrs}></button>',
        "select": '<button type="button" role="combobox" data-size="default" id="target" class="{cls}"{attrs}>Pick</button>',
        "input": '<input type="text" value="Text" id="target" class="{cls}"{attrs}>',
        "textarea": '<textarea id="target" class="{cls}"{attrs}>Text</textarea>',
    }
    slots = {"radio-group": "radio-group-item", "select": "select-trigger"}
    for control, markup in controls.items():
        cls = html.escape(classes(control, slots.get(control, control)))
        for checked in ("unchecked", "checked") if "{state}" in markup else ("",):
            for states in state_sets:
                name = "-".join(filter(None, (control, checked, label(states))))
                add(name, markup.format(state=checked, cls=cls, attrs=attributes(states)), states=states)
        if control in ("input", "textarea"):
            add(f"{control}-narrow", markup.format(cls=cls, attrs=""), width=600)
            add(f"{control}-placeholder", markup.format(cls=cls, attrs=' placeholder="MMMM"')
                .replace(' value="Text"', "").replace(">Text<", "><"))

    text = html.escape(classes("label", "label"))
    label_html = f'<label id="target" class="{text}">Name</label>'
    peer = '<button type="button" class="{0}"{1}></button>'
    checkbox = html.escape(classes("checkbox", "checkbox"))
    input_class = html.escape(classes("input", "input"))
    # `FieldLabel` renders a `Label` with classes of its own.
    field_label = html.escape(merged(classes("label", "label"), "group/field-label peer/field-label flex w-fit gap-2 "
                                     "leading-snug group-data-[disabled=true]/field:opacity-50"))
    add("label-plain", label_html)
    add("label-after-checkbox", peer.format(checkbox, "") + label_html)
    add("label-after-disabled-checkbox", peer.format(checkbox, " disabled") + label_html)
    add("label-before-disabled-checkbox", label_html + peer.format(checkbox, " disabled"))
    add("label-after-disabled-input", f'<input class="{input_class}" disabled>' + label_html)
    add("label-in-disabled-group", f'<div class="group" data-disabled="true">{label_html}</div>')
    for disabled in ("true", "false"):
        add(f"field-label-disabled-{disabled}", f'<div class="group/field" data-disabled="{disabled}">'
            f'<label id="target" class="{field_label}">Name</label></div>')
    fieldset = '<fieldset disabled>{}</fieldset>'
    base, groups = variants("button")
    add("button-in-disabled-fieldset", fieldset.format(
        f'<button id="target" class="{html.escape(merged(base, groups["variant"]["default"], groups["size"]["default"]))}">'
        "Save</button>"))
    return cases


READ = """
(() => JSON.stringify(Object.fromEntries([...document.querySelectorAll('[id]')].map(node => {
  const style = getComputedStyle(node), box = node.getBoundingClientRect();
  return [node.id, {
    ...Object.fromEntries(PROPERTIES.map(name => [name, style.getPropertyValue(name)])),
    box: [box.width, box.height],
    ...(node.matches(':focus-visible') ? {focusVisible: true} : {}),
    ...(node.matches('input, textarea') ? {pseudo: {
      ...(node.placeholder ? {placeholder: getComputedStyle(node, '::placeholder').color} : {}),
      selection: getComputedStyle(node, '::selection').color,
      selectionBackground: getComputedStyle(node, '::selection').backgroundColor,
    }} : {}),
  }];
}))))()
"""
CLASSES = "JSON.stringify([...new Set([...document.querySelectorAll('[class]')].flatMap(n => [...n.classList]))])"


def load_module(path: Path):
    spec = importlib.util.spec_from_file_location(path.stem, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def check_classes(names: list[str], sheet: str) -> None:
    for name in names:
        escaped = re.sub(r"([^\w-])", r"\\\1", name)
        if not MARKERS.match(name) and not re.search(rf"\.{re.escape(escaped)}(?![\w\\-])", sheet):
            raise SystemExit(f"no rule for the class `{name}` (looked for `.{escaped}`)")


def capture(chrome: Path) -> dict:
    module = load_module(SHEET_ORACLE)
    sheet = SHEET.read_text(encoding="utf-8") + EXTRA
    record = {}
    cases = all_cases()
    with tempfile.TemporaryDirectory(prefix="div-component-states-") as directory:
        for width in sorted({case["width"] for case in cases.values()}):
            module.WIDTH, module.HEIGHT = width, HEIGHT
            browser = module.LinuxChrome(chrome)
            launch = browser.harness.device_scale_launch

            def with_mouse(*size, launch=launch):
                # Headless Linux has no mouse, so `(hover: hover)` is false without this.
                flags, override = launch(*size)
                return [*flags, "--blink-settings=primaryHoverType=2,availableHoverTypes=2,"
                                "primaryPointerType=4,availablePointerTypes=4"], override
            browser.harness.device_scale_launch = with_mouse
            with browser:
                browser.client.command("Emulation.setFocusEmulationEnabled", {"enabled": True})
                for name, case in cases.items():
                    if case["width"] != width:
                        continue
                    page = Path(directory) / f"{name}.html"
                    page.write_text(
                        f'<!DOCTYPE html><html lang="en" class="{case["theme"]}"><head><meta charset="utf-8">'
                        f"<title>{name}</title><link rel=stylesheet href='{SHEET.as_uri()}'><style>{EXTRA}</style></head>"
                        f'<body><main class="p-4">{case["html"]}</main></body></html>', encoding="utf-8")
                    browser.load(page)
                    check_classes(json.loads(browser.evaluate(CLASSES)), sheet)
                    if case.get("state") == "hover":
                        x, y = json.loads(browser.evaluate(
                            "(() => { const b = document.getElementById('target').getBoundingClientRect();"
                            "return JSON.stringify([b.x + b.width / 2, b.y + b.height / 2]) })()"))
                        browser.client.command("Input.dispatchMouseEvent", {"type": "mouseMoved", "x": x, "y": y})
                    elif case.get("state") == "focus":
                        browser.evaluate("document.getElementById('target').focus()")
                    read = READ.replace("PROPERTIES", json.dumps(PROPERTIES))
                    record[name] = json.loads(browser.evaluate(read))
                    if case.get("state") == "hover":
                        browser.client.command("Input.dispatchMouseEvent", {"type": "mouseMoved", "x": 1, "y": 1})
    return {name: record[name] for name in cases}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=OUTPUT)
    args = parser.parse_args()
    check_merge()
    first, second = capture(args.chrome.resolve()), capture(args.chrome.resolve())
    if first != second:
        raise SystemExit(f"two runs differ: {[name for name in first if first[name] != second[name]]}")
    lines = ",\n".join(f" {json.dumps(name)}: {json.dumps(value, separators=(',', ':'))}" for name, value in first.items())
    text = f'{{"chromium": "147.0.7727.50", "platform": "linux", "cases": {{\n{lines}\n}}}}\n'
    json.loads(text)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(text, encoding="utf-8", newline="\n")
    print(f"{len(first)} cases, twice the same")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
