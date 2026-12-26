"""The third-party notices of the packaged demo programs.

`tools/release/package_demos.py` uses this module. It lists every package that
Cargo's locked graph links into the programs, the native libraries in their
Skia and the Rust standard library, each with its licence texts. Whatever has
no text, or needs a decision about its text, is a problem that stops the
packaging: nothing is left out in silence.

`div build` writes the same kind of file for an app
(`crates/div-cli/src/notices.rs`); the licence copies come from there, and
`test_package_demos.py` holds the two lists of Skia's libraries together.
"""

from __future__ import annotations

import html
import json
import re
import subprocess
import sys
import tomllib
from dataclasses import dataclass, field
from pathlib import Path

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from tools.licensing.common import SpdxError, copyleft_grant, parse_spdx  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
DECISIONS = ROOT / "licensing" / "package-texts.toml"
SKIA_COPIES = "crates/div-cli/src/licences/skia/"
# The rust-skia revision that SKIA_COPIES belongs to.
SKIA_REVISION = "a31b86ba3b767344d39af3b8c30043003d8fc991"
TARGETS = {
    "windows": "x86_64-pc-windows-msvc",
    "linux": "x86_64-unknown-linux-gnu",
}
RULE = "=" * 78

# Skia's static libraries, without `lib`: what each is, where it comes from
# and its texts. ICU has no copy in the repository: its text is read from
# Skia's own sources.
SKIA_LIBRARIES = (
    (("skia", "skcms", "skottie", "skparagraph", "skresources", "sksg", "skshaper",
      "skunicode_core", "skunicode_icu", "svg"),
     "Skia", "https://skia.org", ("LICENSE-skia",)),
    (("brotli",), "Brotli", "https://github.com/google/brotli", ("LICENSE-brotli",)),
    (("expat",), "Expat", "https://libexpat.github.io", ("LICENSE-expat",)),
    (("freetype", "freetype2"), "FreeType", "https://freetype.org", ("LICENSE-freetype-FTL.TXT",)),
    (("harfbuzz",), "HarfBuzz", "https://harfbuzz.github.io", ("LICENSE-harfbuzz",)),
    (("icu",), "ICU", "https://icu.unicode.org", ()),
    (("jpeg", "jpeg12", "jpeg16"), "libjpeg-turbo", "https://libjpeg-turbo.org",
     ("LICENSE-libjpeg-turbo.md", "LICENSE-libjpeg-turbo-README.ijg")),
    (("png",), "libpng", "http://www.libpng.org/pub/png/libpng.html", ("LICENSE-libpng",)),
    (("webp", "webp_sse41"), "libwebp", "https://chromium.googlesource.com/webm/libwebp",
     ("LICENSE-libwebp",)),
    (("wuffs",), "Wuffs", "https://github.com/google/wuffs", ("LICENSE-wuffs",)),
    (("zlib",), "zlib", "https://zlib.net", ("LICENSE-zlib",)),
)
# rust-skia's own glue, which the package `skia-bindings` covers.
SKIA_GLUE = "skia-bindings"

# Build dependencies whose output is compiled into the programs: the OpenGL
# loader is generated from the Khronos registry.
GENERATORS = ("gl_generator", "khronos_api")

NOT_SHIPPED = frozenset({"target", "test", "tests", "benches", "examples", "fuzz", "doc", "docs", "node_modules"})
LICENCE_NAME = re.compile(r"(LICEN[CS]E|COPYING|UNLICENSE|OFL)S?(?![A-Z0-9])", re.I)
NOTICE_NAME = re.compile(r"(NOTICE|COPYRIGHT|THIRD[_-]?PARTY|PATENT)S?(?![A-Z0-9])", re.I)
TEXT_SUFFIX = re.compile(r"(txt|text|md|markdown|rst|apache|mit|bsd|ijg|\d.*)", re.I)
COPYLEFT_NAME = re.compile(r"GPL|COPYING\.LESSER|COPYING\.LIB", re.I)
# The exception names the GPL to allow combining with it.
LLVM_EXCEPTION = "llvm exceptions to the apache 2.0 license"

# Wording that shows a text is a given licence.
SIGNATURES = {
    "0BSD": "permission to use, copy, modify, and/or distribute this software for any purpose with or without fee",
    "Apache-2.0": "apache license version 2.0, january 2004",
    "BSD-2-Clause": "redistribution and use in source and binary forms",
    "BSD-3-Clause": "redistribution and use in source and binary forms",
    "ISC": "permission to use, copy, modify, and/or distribute this software for any purpose with or without fee",
    "MIT": "permission is hereby granted, free of charge",
    "Unicode-3.0": "unicode license v3",
    "Unlicense": "this is free and unencumbered software",
    "Zlib": "this software is provided 'as-is'",
}


class NoticeError(RuntimeError):
    """The notices cannot be made at all."""


@dataclass
class Component:
    """Something in the programs that has its own licence."""

    name: str
    version: str = ""
    licence: str | None = None
    source: str | None = None
    remark: str | None = None
    texts: list[tuple[str, str]] = field(default_factory=list)

    @property
    def title(self) -> str:
        return f"{self.name} {self.version}".rstrip()


@dataclass(frozen=True)
class Decision:
    """An entry of licensing/package-texts.toml."""

    name: str
    version: str
    licence: str
    files: list[str]
    status: str
    note: str
    # The package that contains it, where it is not a package of its own.
    part_of: str = ""


def load_decisions(path: Path = DECISIONS) -> dict[tuple[str, str], Decision]:
    entries = tomllib.loads(path.read_text(encoding="utf-8")).get("text", [])
    decisions = {}
    for entry in entries:
        decision = Decision(**entry)
        if decision.status not in ("approved", "pending_user_decision"):
            raise NoticeError(f"{path.name}: {decision.name} has the unknown status {decision.status!r}")
        if (decision.name, decision.version) in decisions:
            raise NoticeError(f"{path.name}: {decision.name} {decision.version} is there twice")
        decisions[decision.name, decision.version] = decision
    return decisions


# --------------------------------------------------------------------------
# Which packages
# --------------------------------------------------------------------------


def cargo(root: Path, *arguments: str) -> str:
    done = subprocess.run(["cargo", *arguments], cwd=root, capture_output=True, text=True, encoding="utf-8")
    if done.returncode:
        raise NoticeError(f"cargo {arguments[0]} failed:\n{done.stderr.strip()}")
    return done.stdout


def linked_packages(root: Path, packages: list[str], system: str, offline: bool = False) -> set[tuple[str, str]]:
    """Name and version of each package linked into `packages` when one
    command builds them together with the feature `system`: Cargo joins the
    features that they ask for."""
    selected = [word for package in packages for word in ("--package", package)]
    network = ["--offline"] if offline else []
    common = ["tree", "--locked", *network, "--prefix", "none", "--format", "{p}",
              "--target", TARGETS[system], "--features", system, *selected]
    linked = parse_tree(cargo(root, *common, "--edges", "normal"))
    built = parse_tree(cargo(root, *common, "--edges", "normal,build"))
    return linked | {package for package in built if package[0] in GENERATORS}


def parse_tree(text: str) -> set[tuple[str, str]]:
    found = set()
    for line in filter(None, map(str.strip, text.splitlines())):
        match = re.match(r"(\S+) v(\S+)", line)
        if not match:
            raise NoticeError(f"cannot read this line of cargo tree: {line}")
        found.add((match[1], match[2]))
    return found


def package_components(root: Path, linked: set[tuple[str, str]], offline: bool = False) -> list[Component]:
    network = ["--offline"] if offline else []
    metadata = json.loads(cargo(root, "metadata", "--locked", *network, "--all-features", "--format-version", "1"))
    known = {(package["name"], package["version"]): package for package in metadata["packages"]}
    if missing := sorted(linked - known.keys()):
        raise NoticeError(f"cargo metadata does not list {missing}")
    return [component(known[key], root) for key in sorted(linked) if not is_program(known[key], root)]


def is_program(package: dict, root: Path) -> bool:
    """The demos themselves are Div's own code, which LICENSE and NOTICE cover."""
    return (root / "examples") in Path(package["manifest_path"]).parents


# --------------------------------------------------------------------------
# Their texts
# --------------------------------------------------------------------------


def is_text(name: str) -> bool:
    stem, dot, suffix = name.rpartition(".")
    return not dot or not stem or bool(TEXT_SUFFIX.fullmatch(suffix))


def is_licence(name: str) -> bool:
    return bool(is_text(name) and LICENCE_NAME.match(name))


def is_notice(name: str) -> bool:
    return bool(is_text(name) and (LICENCE_NAME.match(name) or NOTICE_NAME.match(name)))


def notice_files(folder: Path, skip: Path | None = None) -> list[Path]:
    """The licence and notice files of a package, those of vendored code in it
    included."""
    found, folders = [], []
    everything = folder.name.upper() in ("LICENSES", "LICENCES")
    for path in sorted(folder.iterdir()):
        if path.is_dir():
            if (not path.name.startswith(".") and path.name not in NOT_SHIPPED and path != skip
                    and not (path / "Cargo.toml").is_file()):
                folders.append(path)
        elif is_notice(path.name) or (everything and is_text(path.name)):
            found.append(path)
    for path in folders:
        found += notice_files(path, skip)
    return found


def repository_files(package: Path) -> list[Path]:
    """The licence and notice files of the repository that `package` is in."""
    for folder in package.parents:
        files = [path for path in sorted(folder.iterdir()) if path.is_file() and is_notice(path.name)]
        if any(is_licence(path.name) for path in files):
            return files
        if (folder / ".git").exists():
            break
    return []


def read_text(path: Path) -> str:
    return path.read_bytes().decode("utf-8-sig", errors="replace")


def component(package: dict, root: Path) -> Component:
    folder = Path(package["manifest_path"]).parent
    # Skia's folder is a whole repository; SKIA_LIBRARIES has what is built of it.
    files = notice_files(folder, skip=folder / "skia" if package["name"] == SKIA_GLUE else None)
    base = folder
    texts = [(path.relative_to(folder).as_posix(), path) for path in files]
    from_registry = (package["source"] or "").startswith(("registry+", "sparse+"))
    if not from_registry and not any(is_licence(path.name) for path in files if path.parent == base):
        texts += [(path.name, path) for path in repository_files(folder)]
    own = package["repository"] or package["homepage"]
    return Component(
        name=package["name"], version=package["version"], licence=package["license"], source=own,
        texts=[(name, "" if COPYLEFT_NAME.search(path.name) else read_text(path)) for name, path in texts])


def flat(text: str) -> str:
    text = re.sub(r"^\s*(?://+|--+|;+)", "", text, flags=re.M)
    return re.sub(r"[\s*#>`]+", " ", text.replace("’", "'").replace("‘", "'")).lower()


def covers(expression: str, texts: list[str]) -> bool:
    """Whether `texts` hold a licence for every part of the SPDX expression."""
    bodies = [flat(text) for text in texts]

    def has(node) -> bool:
        if node[0] in ("id", "with"):
            signature = SIGNATURES.get(node[1])
            return signature is not None and any(signature in body for body in bodies)
        if node[0] == "and":
            return has(node[1]) and has(node[2])
        return has(node[1]) or has(node[2])

    return has(parse_spdx(expression.replace("/", " OR ")))


def settle(entry: Component, decisions: dict[tuple[str, str], Decision], root: Path) -> list[str]:
    """Complete a package's texts from the recorded decisions. Returns what is
    still wrong with them."""
    problems = []
    decision = decisions.get((entry.name, entry.version))
    if decision and decision.licence != entry.licence:
        decision = None
    for name, body in entry.texts:
        if decision and decision.status == "approved":
            break
        if COPYLEFT_NAME.search(name.rsplit("/", 1)[-1]):
            problems.append(f"{entry.title}: its file {name} is named after a copyleft licence (it was not read)")
        elif copyleft_grant(body) and LLVM_EXCEPTION not in flat(body):
            problems.append(f"{entry.title}: its file {name} places something under a copyleft licence")
    entry.texts = [(name, body) for name, body in entry.texts if body]
    if not entry.licence:
        return [*problems, f"{entry.title}: it declares no licence"]
    try:
        if covers(entry.licence, [body for _, body in entry.texts]) and decision is None:
            return problems
    except SpdxError as error:
        return [*problems, f"{entry.title}: its licence {entry.licence!r} cannot be read: {error}"]
    if decision is None:
        return [*problems, f"{entry.title}: no licence text for {entry.licence}, and no entry in {DECISIONS.name}"]
    entry.texts += [(f"{Path(file).name}, from Div's repository", read_text(root / file)) for file in decision.files]
    entry.remark = decision.note
    if decision.status != "approved":
        problems.append(f"{entry.title}: its licence texts wait for a decision ({DECISIONS.name})")
    return problems


def contained(linked: list[Component], decisions: dict[tuple[str, str], Decision],
              root: Path) -> tuple[list[Component], list[str]]:
    """The entries for software inside a linked package that brings no notice
    of it."""
    names = {entry.name for entry in linked}
    found, problems = [], []
    for decision in decisions.values():
        if decision.part_of not in names:
            continue
        entry = Component(decision.name, decision.version, decision.licence,
                          remark=f"Part of {decision.part_of}. {decision.note}",
                          texts=[(Path(file).name, read_text(root / file)) for file in decision.files])
        if not covers(decision.licence, [body for _, body in entry.texts]):
            problems.append(f"{entry.title}: its licence text is missing ({DECISIONS.name})")
        elif decision.status != "approved":
            problems.append(f"{entry.title}: its licence text waits for a decision ({DECISIONS.name})")
        found.append(entry)
    return found, problems


def skia_components(libraries: Path, source: Path | None, decisions: dict[tuple[str, str], Decision],
                    root: Path) -> tuple[list[Component], list[str]]:
    """Skia and what is built into it, from the static libraries of its build."""
    found: dict[str, Component] = {}
    problems = []
    for path in sorted(libraries.iterdir()):
        if path.suffix not in (".a", ".lib"):
            continue
        library = path.stem.removeprefix("lib")
        if library == SKIA_GLUE:
            continue
        known = next((entry for entry in SKIA_LIBRARIES if library in entry[0]), None)
        if known is None:
            raise NoticeError(f"{path.name} is a library in Skia's build that has no entry in SKIA_LIBRARIES")
        _, name, url, copies = known
        if name in found:
            continue
        entry = Component(name=name, source=url, remark=None if name == "Skia" else "Built into Skia.")
        entry.texts = [(copy, read_text(root / SKIA_COPIES / copy)) for copy in copies]
        found[name] = entry
        if name == "ICU":
            decision = next((value for value in decisions.values() if value.name == "ICU"), None)
            if decision is None:
                raise NoticeError(f"{DECISIONS.name} has no entry for ICU")
            entry.version, entry.licence = decision.version, decision.licence
            entry.remark = f"Built into Skia. {decision.note}"
            if decision.status != "approved":
                problems.append(f"{entry.title}: its licence text waits for a decision ({DECISIONS.name})")
            file = source / decision.files[0] if source else None
            if file and file.is_file():
                entry.texts = [(f"LICENSE of {name} in Skia's sources", read_text(file))]
            else:
                problems.append(f"{entry.title}: its licence text is missing; pass --skia-source with Skia's sources")
    if "Skia" not in found:
        raise NoticeError(f"no Skia libraries in {libraries.name}")
    return list(found.values()), problems


def fetched_skia(root: Path) -> Path:
    """Skia's sources, where Cargo put them with rust-skia."""
    metadata = json.loads(cargo(root, "metadata", "--locked", "--offline", "--all-features", "--format-version", "1"))
    manifest = next(package["manifest_path"] for package in metadata["packages"] if package["name"] == SKIA_GLUE)
    return Path(manifest).with_name("skia")


def standard_library(root: Path) -> tuple[Component, str]:
    """The Rust standard library, from the notices in the toolchain, and the
    commit of that toolchain."""

    def rustc(*arguments: str) -> str:
        done = subprocess.run(["rustc", *arguments], cwd=root, capture_output=True, text=True, check=True)
        return done.stdout.strip()

    about = dict(line.split(": ", 1) for line in rustc("-vV").splitlines() if ": " in line)
    page = Path(rustc("--print", "sysroot")) / "share/doc/rust/COPYRIGHT-library.html"
    if not page.is_file():
        raise NoticeError(f"the Rust toolchain {about['release']} has no {page.name}")
    texts = [(page.name, plain_text(read_text(page))), ("Apache-2.0", read_text(root / "LICENSE"))]
    return Component(name="The Rust standard library", version=about["release"], licence="MIT OR Apache-2.0",
                     source="https://www.rust-lang.org", texts=texts), about["commit-hash"]


def plain_text(page: str) -> str:
    """The text of an HTML page's body."""
    body = re.sub(r"\A.*?<body[^>]*>", "", page, flags=re.S | re.I)
    lines = [line.rstrip() for line in html.unescape(re.sub(r"<[^>]*>", "", body)).splitlines()]
    return re.sub(r"\n{3,}", "\n\n", "\n".join(lines)).strip("\n") + "\n"


# --------------------------------------------------------------------------
# The file
# --------------------------------------------------------------------------


def render(title: str, components: list[Component]) -> str:
    """The list of components, then each different text once."""
    numbers: dict[str, int] = {}
    owners: dict[int, list[str]] = {}
    listing = []
    for entry in components:
        used = []
        for name, body in entry.texts:
            body = "\n".join(line.rstrip() for line in body.splitlines()).strip("\n") + "\n"
            number = numbers.setdefault(body, len(numbers) + 1)
            owner = f"  {entry.title} ({name})"
            if owner not in owners.setdefault(number, []):
                owners[number].append(owner)
            if number not in used:
                used.append(number)
        listing.append(entry.title)
        listing += [f"    {label}{value}" for label, value in
                    (("Licence: ", entry.licence), ("Source: ", entry.source), ("", entry.remark)) if value]
        listing.append(f"    Texts: {', '.join(map(str, used))}" if used else "    ITS LICENCE TEXT IS MISSING HERE.")
        listing.append("")
    parts = [f"Third-party notices for {title}\n",
             "These programs contain the software listed here. The licence and notice texts of\n"
             "each entry follow the list, under the numbers it gives.\n",
             f"{RULE}\nSoftware\n{RULE}\n", "\n".join(listing)]
    for body, number in numbers.items():
        parts.append("\n".join([RULE, f"Text {number}", *owners[number], RULE, "", body]))
    return "\n".join(parts)


@dataclass
class Notices:
    components: list[Component]
    problems: list[str]
    rust_commit: str

    @property
    def packages(self) -> set[tuple[str, str]]:
        return {(entry.name, entry.version) for entry in self.components}


def collect(root: Path, packages: list[str], system: str, libraries: Path | None, source: Path | None = None,
            offline: bool = False) -> Notices:
    """The notices of `packages` built together for `system`. Without
    `libraries`, Skia's build is left to a later call."""
    decisions = load_decisions(root / "licensing" / DECISIONS.name)
    problems = []
    components = package_components(root, linked_packages(root, packages, system, offline), offline)
    for entry in components:
        problems += settle(entry, decisions, root)
    inside, more = contained(components, decisions, root)
    components += inside
    problems += more
    if f"#{SKIA_REVISION}" not in (root / "Cargo.lock").read_text(encoding="utf-8"):
        raise NoticeError(f"the licence copies in {SKIA_COPIES} belong to another rust-skia than Cargo.lock's")
    if libraries is not None:
        native, more = skia_components(libraries, source, decisions, root)
        components += native
        problems += more
    rust, commit = standard_library(root)
    return Notices([*components, rust], problems, commit)
