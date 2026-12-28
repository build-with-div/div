"""Find upstream citations and port-style wording in Div's tracked files.

A *citation* names an upstream source file (`box_border_painter.cc`,
`third_party/blink/renderer/core/layout/block_node.h`). A *claim* is
port-style wording ("ported from", "extracted from", "mirrors") next to an
upstream name (Blink, Chromium, Skia...) without a file name. Results carry
the Div path, the line number, the cited name and a wording class, never the
line itself, so the tools that use them print no file content.
"""

from __future__ import annotations

import re
from dataclasses import dataclass
from pathlib import Path, PurePosixPath

SCAN_ROOTS = ("crates/", "tools/", "tests/", "include/")
TEXT_SUFFIXES = frozenset({
    ".rs", ".py", ".md", ".toml", ".txt", ".h", ".c", ".cc", ".cpp", ".css", ".js", ".mjs", ".ts",
    ".tsx", ".sh", ".ps1", ".html", ".htm", ".xht", ".svg", ".json", ".jsonl", ".csv", ".tsv",
    ".tmpl", ".in", ".conf", ".yml", ".yaml", ".idl",
})

# Upstream source extensions. `.c` and `.css` also name Div's own files and
# system headers, so they count only with an upstream directory or word.
_STRONG_EXT = r"cc|cpp|cxx|hh|hpp|mm|json5|idl|pdl|gni?|h"
_WEAK_EXT = r"c|css|js|mjs"
_CITATION = re.compile(
    r"(?<![\w/.\-])((?:[A-Za-z0-9_.\-]+/)*[A-Za-z0-9_\-]+(?:\.[A-Za-z0-9_\-]+)*\.(" + _STRONG_EXT + "|" + _WEAK_EXT
    + r"))(?![\w\-]|\.\w)"
)
_UPSTREAM_DIR = re.compile(
    r"^(?:third_party|blink|renderer|core|platform|modules|cc|ui|gfx|skia|src|components|base|"
    r"services|content|chrome|net|viz|web_tests|wtf|include/core|minikin)/"
)
# Names of upstream code bases. "Chrome" (the browser whose output Div
# matches) and WPT (whose tests Div's porter converts) are not among them:
# behaviour descriptions and test ports are recorded elsewhere.
UPSTREAM_WORDS = re.compile(
    r"(?:\b(?:Blink|Chromium|Skia|WebKit|LayoutNG|AOSP|Minikin|Gecko|Servo|Mozilla|HarfBuzz|"
    r"FreeType|ICU|third_party)\b|\b(?:cc|gfx|blink|skia|ui)::)"
)
# Port-style wording. Plain "port", "follow" and "match" are too common in
# Div's own prose, so they count only in these forms.
PORT_WORDING = re.compile(
    r"\b(?:ported|ports|porting|port\s+of|a\s+port|extracted|mirror(?:s|ed|ing)?|"
    r"translat(?:ed|ion)\s+(?:of|from)|transliterat\w*|derived\s+from|adapted\s+from|copied\s+from|"
    r"taken\s+from|lifted\s+from|line[\s-]by[\s-]line|character[\s-]by[\s-]character|"
    r"verbatim|follows?\s+(?:Blink|Chromium|Skia|WebKit)'s|as\s+in\s+(?:Blink|Chromium|Skia|WebKit)'s)\b",
    re.I,
)
# Behaviour stated as an engine's own ("Linux Blink uses ...", "as Blink stores
# it"), in a comment of Div's source. Tools, tests, benches and examples are left
# out, and so is a comment that names a recording within WINDOW lines, which
# shows the behaviour instead, and a comparison ("similar to how Blink ...").
_ENGINE = r"(?:(?:Linux|Windows|Mac|macOS|Android|ChromeOS)\s+)?(?:Blink|WebKit|LayoutNG)"
_ENGINE_VERB = (
    r"(?:uses?|treats?|keeps?|stores?|appl(?:y|ies)|computes?|rounds?|clips?|snaps?|falls?\s+back|resolves?|"
    r"draws?|paints?|selects?|picks?|clamps?|returns?|lays?\s+out|packs?|sorts?|caches?|shapes?|adds?|sets?|"
    r"builds?|reads?|writes?|ignores?|skips?|maps?|converts?|truncates?|floors?|chooses?|places?|measures?|"
    r"scales?|aligns?)"
)
ENGINE_CLAIM = re.compile(
    r"\b" + _ENGINE + r"(?:'s(?:\s+[\w-]+){1,3})?\s+" + _ENGINE_VERB + r"\b|\bas\s+" + _ENGINE + r"\s+" + _ENGINE_VERB + r"\b"
)
ENGINE_COMPARISON = re.compile(r"\b(?:similar\s+to\s+how|like\s+how|unlike|compared\s+(?:to|with))\s+" + _ENGINE + r"\b",
                               re.I)
RECORDING_NAME = re.compile(r"\b[a-z0-9]+(?:-[a-z0-9]+)*-v\d+\b|tests/fidelity/fixtures/")
_COMMENT = re.compile(r"(?://[/!]?|#|^\s*/?\*+)(.*)$")


def engine_claims_apply(path: str) -> bool:
    """Engine wording counts in Div's own source, not in tools, tests, benches or examples."""
    pure = PurePosixPath(path)
    if not path.startswith(("crates/", "include/")):
        return False
    if {"tests", "benches", "examples"} & set(pure.parts):
        return False
    return not pure.stem.endswith(("_tests", "_test")) and pure.stem != "tests"


# Common system and toolchain headers that Div's C and FFI code names.
SYSTEM_HEADERS = frozenset({
    "stdio.h", "stdlib.h", "stdint.h", "stddef.h", "stdbool.h", "string.h", "math.h", "assert.h",
    "limits.h", "errno.h", "windows.h", "winuser.h", "wingdi.h", "dwrite.h", "d2d1.h", "uiautomation.h",
    "unistd.h", "dlfcn.h", "pthread.h", "time.h", "signal.h", "inttypes.h", "float.h", "ctype.h",
    "wchar.h", "locale.h", "setjmp.h", "stdarg.h", "fcntl.h", "dirent.h", "x11/xlib.h", "xlib.h",
    "wayland-client.h", "xkbcommon.h", "ft2build.h", "hb.h", "fontconfig.h", "gl.h", "egl.h",
    "objbase.h", "shobjidl.h", "commctrl.h", "shellapi.h", "ole2.h", "oleacc.h", "dwmapi.h",
    "shellscalingapi.h", "winrt.h", "versionhelpers.h", "imm.h", "uxtheme.h", "yvals_core.h", "vcruntime.h",
    "corecrt.h", "sal.h",
})
# Div's own header names, including the pre-rename ones that migration tools name.
OWN_PREFIXES = ("div", "openui")
WINDOW = 3  # lines either side that share a comment's wording
# Wording about Div's WPT test porter ("ported tests"), not about code.
TEST_PORTING = re.compile(
    r"\b(?:ported|porting|ports?)\b[^.\n]{0,24}\btests?\b|\btests?\b[^.\n]{0,24}\b(?:ported|porting)\b|"
    r"\bnot[_ ]ported\b|\bWPT\s+ports?\b|\bports?\s+of\s+WPT\b|\btests?\b[^\n]{0,60}\bwe(?:'ve|\s+have)\s+ported\b|"
    r"\bextracted\s+from\b[^\n]{0,60}\bweb_tests\b|<th>Ported</th>|\b(?:total_)?ported\b[\"'\]]",
    re.I,
)
# Identifiers that look like header names in code (`self.h`, `n.h`).
NOT_HEADERS = frozenset({"self", "this", "cls", "n", "a", "b", "c", "x", "y", "w", "h", "s", "p", "include",
                         "probe"})
# Links into upstream source browsers: the file path follows the revision.
_UPSTREAM_URL = re.compile(
    r"https?://(?:chromium\.googlesource\.com|skia\.googlesource\.com|source\.chromium\.org|"
    r"cs\.chromium\.org|github\.com/(?:chromium|google/skia|web-platform-tests))/\S*?"
    r"/(?:\+|blob|tree|\+/refs/tags|\+/refs/heads)/[^/\s]+/([^\s?#)>\]\"'`,;]+)"
)


@dataclass(frozen=True)
class Finding:
    """One citation (`name` set) or one claim without a file (`name` None)."""

    path: str
    line: int
    name: str | None
    wording: str  # "port", "reference" or "engine" (an engine's behaviour, no file)

    def key(self) -> str:
        return self.name if self.name is not None else f"<{self.wording} claim without a file>"


# Licence texts and the notice files generated from the ledger record
# provenance rather than claim it.
NOTICE_FILES = re.compile(r"^(?:LICEN[CS]E|COPYING|NOTICE|OFL|THIRD_PARTY)(?:[-_.].*)?$", re.I)


def scanned(path: str, excludes: tuple[str, ...] = ()) -> bool:
    if not path.startswith(SCAN_ROOTS):
        return False
    if NOTICE_FILES.match(PurePosixPath(path).name):
        return False
    if any(path == e or (e.endswith("/") and path.startswith(e)) for e in excludes):
        return False
    return PurePosixPath(path).suffix.lower() in TEXT_SUFFIXES


def own_names(tracked: list[str]) -> tuple[set[str], set[str]]:
    """Basenames and paths of Div's own files, so that citations of them are
    not taken for upstream ones."""
    return {PurePosixPath(p).name.lower() for p in tracked}, {p.lower() for p in tracked}


def _is_own(token: str, basenames: set[str], paths: set[str]) -> bool:
    lowered = token.lower().lstrip("./")
    if "/" not in lowered:
        return lowered in basenames
    return any(path == lowered or path.endswith("/" + lowered) for path in paths)


def scan_text(path: str, text: str, basenames: set[str], paths: set[str]) -> list[Finding]:
    lines = text.splitlines()
    upstream_line = [bool(UPSTREAM_WORDS.search(line)) for line in lines]
    port_line = [bool(PORT_WORDING.search(line)) and not TEST_PORTING.search(line) for line in lines]
    findings: list[Finding] = []
    cited_lines: set[int] = set()

    def near(flags: list[bool], index: int) -> bool:
        return any(flags[max(0, index - WINDOW): index + WINDOW + 1])

    for index, line in enumerate(lines):
        for match in _CITATION.finditer(line):
            token, ext = match.group(1), match.group(2).lower()
            bare = token.lower().lstrip("./")
            if bare in SYSTEM_HEADERS or PurePosixPath(bare).name in SYSTEM_HEADERS:
                continue
            if _is_own(token, basenames, paths) or PurePosixPath(bare).name.startswith(OWN_PREFIXES):
                continue
            if PurePosixPath(bare).stem in NOT_HEADERS and not _UPSTREAM_DIR.match(bare):
                continue
            strong = re.fullmatch(_STRONG_EXT, ext) is not None
            # A style sheet or data file under a bare `src/` is an app's own
            # (`src/cards.css`); upstream ones carry a longer path or an upstream word.
            upstream_dir = _UPSTREAM_DIR.match(bare) and not bare.startswith("src/")
            if not strong and not (upstream_dir or upstream_line[index]):
                continue
            if bare.startswith(("crates/", "tools/", "tests/", "include/", "examples/", "docs/", "site/")):
                continue
            name = token.lstrip("./")
            wording = "port" if near(port_line, index) else "reference"
            findings.append(Finding(path, index + 1, name, wording))
            cited_lines.add(index)
    for index, line in enumerate(lines):
        for match in _UPSTREAM_URL.finditer(line):
            name = match.group(1).rstrip(".")
            if not re.search(r"\.(?:" + _STRONG_EXT + "|" + _WEAK_EXT + r")$", name, re.I):
                continue
            if any(f.line == index + 1 and f.name == name for f in findings):
                continue
            wording = "port" if near(port_line, index) else "reference"
            findings.append(Finding(path, index + 1, name, wording))
            cited_lines.add(index)
    for index, flag in enumerate(port_line):
        if not flag:
            continue
        # The wording and an upstream name share the line, or the name opens
        # the next one ("ported from\n// Blink's ...").
        if not any(upstream_line[i] for i in range(index, min(len(lines), index + 2))):
            continue
        if any(i in cited_lines for i in range(max(0, index - WINDOW), index + WINDOW + 1)):
            continue
        findings.append(Finding(path, index + 1, None, "port"))
    if engine_claims_apply(path):
        claimed = {f.line for f in findings}
        for index, line in enumerate(lines):
            comment = _COMMENT.search(line)
            if not comment or not ENGINE_CLAIM.search(comment.group(1)):
                continue
            before = _COMMENT.search(lines[index - 1]) if index else None
            if ENGINE_COMPARISON.search((before.group(1) if before else "") + " " + comment.group(1)):
                continue
            if any(RECORDING_NAME.search(lines[i]) for i in range(max(0, index - WINDOW), min(len(lines), index + WINDOW + 1))):
                continue
            if any(abs(other - (index + 1)) <= WINDOW for other in claimed):
                continue
            findings.append(Finding(path, index + 1, None, "engine"))
    return findings


def read_text(file: Path) -> str | None:
    raw = file.read_bytes()
    if b"\0" in raw[:8192]:
        return None
    return raw.decode("utf-8", errors="replace")


def scan_repository(root: Path, tracked: list[str], excludes: tuple[str, ...] = ()) -> list[Finding]:
    basenames, paths = own_names(tracked)
    findings: list[Finding] = []
    for path in tracked:
        if not scanned(path, excludes):
            continue
        file = root / path
        if not file.is_file() or file.is_symlink():
            continue
        text = read_text(file)
        if text is None:
            continue
        findings.extend(scan_text(path, text, basenames, paths))
    return findings
