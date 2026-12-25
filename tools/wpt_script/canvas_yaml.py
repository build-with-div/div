"""RFC 0005 Amendment 2, point 2: check every generated canvas page against
the names in the canvas YAML files.

Runs only in CI, where the pinned WPT checkout exists; PyYAML 6.0.3 (MIT) is
installed there at that exact version and is used only to read the YAML. No
code from the YAML runs: names and `enabled` take only the template forms in
use at the pin, and any other form fails the check.

Original work. The naming rules follow the amendment's description of
`gentest.py`:

- variant parameters merge in dimension order;
- each `multi_files` dimension appends its variant name, unless the merged
  `append_variants_to_name` is false;
- `name2dir.yaml` picks the directory by longest prefix;
- an undefined template name renders as nothing.
"""

from __future__ import annotations

import ast
import collections
import itertools
import re
import sys
from pathlib import Path

YAML_DIR = "html/canvas/tools/yaml"
ELEMENT_DIR = "html/canvas/element"
TEMPLATE = re.compile(r"\{\{\s*(.*?)\s*\}\}", re.DOTALL)
INDEXED = re.compile(r"variant_names\[(\d+)\]")
ENABLED_IN = re.compile(r"variant_names\[(\d+)\]\s+in\s+(\[.*\])", re.DOTALL)


class CheckError(Exception):
    pass


def _value(expression: str, params: dict) -> str:
    match = INDEXED.fullmatch(expression)
    if match:
        names = params.get("variant_names") or []
        index = int(match.group(1))
        return names[index] if index < len(names) else ""
    if re.fullmatch(r"[A-Za-z_]\w*", expression):
        value = params.get(expression)
        return "" if value is None else str(value)
    raise CheckError(f"template form outside the pin: {{{{ {expression} }}}}")


def render(text: str, params: dict) -> str:
    return TEMPLATE.sub(lambda m: _value(m.group(1), params), text)


def enabled(params: dict) -> bool:
    value = params.get("enabled", True)
    if isinstance(value, bool):
        return value
    text = str(value).strip()
    match = TEMPLATE.fullmatch(text)
    if not match:
        raise CheckError(f"`enabled` form outside the pin: {text!r}")
    inner = ENABLED_IN.fullmatch(match.group(1))
    if not inner:
        raise CheckError(f"`enabled` form outside the pin: {text!r}")
    names = params.get("variant_names") or []
    index = int(inner.group(1))
    choices = ast.literal_eval(inner.group(2))
    return index < len(names) and names[index] in choices


def dimensions(entry: dict) -> list[list[tuple[str, dict]]]:
    variants = entry.get("variants")
    if not variants:
        return []
    if isinstance(variants, dict):
        variants = [variants]
    return [[(name, params or {}) for name, params in dimension.items()]
            for dimension in variants]


def layouts(entry: dict, count: int) -> list[str]:
    layout = entry.get("variants_layout")
    if layout is None:
        return ["multi_files"] * count
    if len(layout) != count:
        raise CheckError(f"{entry.get('name')}: variants_layout has {len(layout)} "
                         f"entries for {count} dimensions")
    return list(layout)


def element_names(entry: dict) -> tuple[set[str], set[str]]:
    """(enabled, disabled) file names (`name` or `name-manual`) this entry
    gives an element page, before the directory is chosen."""
    dims = dimensions(entry)
    layout = layouts(entry, len(dims))
    on: set[str] = set()
    files: dict[str, bool] = {}
    combos = itertools.product(*dims) if dims else [()]
    for combo in combos:
        params = {k: v for k, v in entry.items() if k not in ("variants", "variants_layout")}
        names = []
        file_names = []
        for (name, variant), kind in zip(combo, layout):
            params.update(variant)
            names.append(name)
            if kind == "multi_files":
                file_names.append(name)
        params["variant_names"] = names
        params["variant_name"] = ".".join(names)
        params["file_variant_name"] = ".".join(file_names)
        canvas_types = params.get("canvas_types", ["HtmlCanvas", "OffscreenCanvas", "Worker"])
        if "HtmlCanvas" not in canvas_types:
            continue
        name = render(str(entry["name"]), params)
        if file_names and params.get("append_variants_to_name", True):
            name = f"{name}.{params['file_variant_name']}"
        # `manual:` is set without a value; its presence counts.
        if "manual" in params and params["manual"] is not False:
            name += "-manual"
        files[name] = files.get(name, False) or enabled(params)
    on = {name for name, is_on in files.items() if is_on}
    return on, set(files) - on


def directory(name: str, name2dir: dict) -> str:
    best = ""
    for prefix in name2dir:
        if name.startswith(prefix) and len(prefix) > len(best):
            best = prefix
    if not best:
        raise CheckError(f"{name}: no name2dir prefix")
    return name2dir[best]


def check(wpt_root: Path, generated: set[str], leftovers: set[str],
          manual: set[str]) -> list[str]:
    """The check's failures (empty when it passes) and a count summary on
    stdout. `generated` holds every generated element page, relative to the
    WPT root."""
    import yaml  # CI only: PyYAML 6.0.3, pinned in the workflow.

    yaml_dir = wpt_root / YAML_DIR
    candidates = [yaml_dir.parent / "name2dir.yaml", yaml_dir / "name2dir.yaml"]
    found = [path for path in candidates if path.is_file()]
    if not found:
        names = sorted(path.relative_to(yaml_dir.parent).as_posix()
                       for path in yaml_dir.parent.rglob("*") if path.is_file())
        return [f"no name2dir.yaml; tools has: {names}"]
    name2dir = yaml.safe_load(found[0].read_text(encoding="utf-8"))
    failures: list[str] = []
    owners: dict[str, list[str]] = collections.defaultdict(list)
    disabled: set[str] = set()
    entries = 0
    for path in sorted(yaml_dir.glob("*.yaml")):
        if path.name == "name2dir.yaml":
            continue
        data = yaml.safe_load(path.read_text(encoding="utf-8")) or []
        for entry in data:
            entries += 1
            if "meta" in entry:
                failures.append(f"{path.name}: `meta` entry")
                continue
            if str(entry.get("name", "")).startswith("DISABLED"):
                continue
            try:
                on, off = element_names(entry)
            except CheckError as error:
                failures.append(f"{path.name}: {error}")
                continue
            for name in on:
                page = f"{ELEMENT_DIR}/{directory(name, name2dir)}/{name}.html"
                owners[page].append(f"{path.name}:{entry['name']}")
            for name in off:
                disabled.add(f"{ELEMENT_DIR}/{directory(name, name2dir)}/{name}.html")
    expected = set(owners)
    # A reftest's reference page (`-expected.html`) is generated with it and
    # is named after it, so it is not compared on its own.
    references = {page for page in generated if page.endswith("-expected.html")}
    generated = generated - references
    for page, entries_of in sorted(owners.items()):
        if len(entries_of) > 1:
            failures.append(f"{page}: named by {len(entries_of)} entries")
    missing = sorted(expected - generated)
    extra = sorted(generated - expected - leftovers)
    failures += [f"enabled name has no page: {page}" for page in missing]
    failures += [f"generated page has no entry: {page}" for page in extra]
    failures += [f"disabled name has a page: {page}" for page in sorted(disabled & generated)]
    failures += [f"leftover gained an entry: {page}" for page in sorted(leftovers & expected)]
    failures += [f"leftover disappeared: {page}" for page in sorted(leftovers - generated)]
    manual_now = {page for page in generated & expected if page.endswith("-manual.html")}
    if manual_now != manual:
        failures.append(f"manual pages changed: {sorted(manual_now ^ manual)}")
    print(f"yaml entries: {entries}; names with a page: {len(expected & generated)}; "
          f"disabled names: {len(disabled)}; leftovers: {len(leftovers & generated)}",
          file=sys.stderr)
    return failures
