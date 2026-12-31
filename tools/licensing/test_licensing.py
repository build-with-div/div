"""Tests of the licence guard: shared library, fetch tool, notice generator,
provenance check, dependency licence check and pull request Sources check.

Every header here is made up. Copyleft phrases are assembled at run time so
that no file in the repository carries one. Nothing touches the network.
"""

from __future__ import annotations

import base64
import contextlib
import hashlib
import io
import os
import shutil
import stat
import subprocess
import tempfile
import textwrap
import unittest
from pathlib import Path
from unittest import mock

from tools.licensing import (
    check_dependency_licences, check_pr_sources, check_provenance, citations, common, fetch_upstream,
    generate_notices, rust_items,
)

GNU = "GNU "
LESSER = GNU + "Lesser General " + "Public License"
GENERAL = GNU + "General " + "Public License"
MOZILLA = "Mozilla " + "Public License"
SECRET = "SENTINEL-BODY-7f3a"
SPDX = "SPDX-License-" + "Identifier: "  # must never appear in output, logs or disk

CHROMIUM_HEADER = ("// Copyright 2024 The Chromium Authors\n"
                   "// Use of this source code is governed by a BSD-style license that can be\n"
                   "// found in the LICENSE file.\n\n")
BSD2_HEADER = textwrap.dedent("""\
    /*
     * Copyright (C) 2010 Example Inc. All rights reserved.
     *
     * Redistribution and use in source and binary forms, with or without
     * modification, are permitted provided that the following conditions
     * are met:
     * 1. Redistributions of source code must retain the above copyright
     *    notice, this list of conditions and the following disclaimer.
     * 2. Redistributions in binary form must reproduce the above copyright
     *    notice, this list of conditions and the following disclaimer in the
     *    documentation and/or other materials provided with the distribution.
     *
     * THIS SOFTWARE IS PROVIDED BY THE AUTHORS "AS IS".
     */
    """)
BSD3_HEADER = BSD2_HEADER.replace(
    " *\n * THIS", " * 3. Neither the name of Example nor the names of its contributors may be\n"
                  " *    used to endorse or promote products derived from this software.\n *\n * THIS")
COPYLEFT_HEADER = ("/*\n * Copyright (C) 2001 Example\n *\n * This library is free software; you can redistribute it\n"
                   f" * and/or modify it under the terms of the {LESSER} as published by\n"
                   " * the Free Software Foundation; either version 2 of the License.\n */\n")
TRI_HEADER = ("/* ***** BEGIN LICENSE BLOCK *****\n * Version: " + "MPL" + " 1.1/" + "GPL" + " 2.0/" + "LGPL"
              + " 2.1\n * ***** END LICENSE BLOCK ***** */\n")


def body(header: str) -> str:
    return header + f"\nint f() {{ return 0; }}  // {SECRET}\n"


class SpdxTests(unittest.TestCase):
    def test_allowed_expressions(self):
        for expression in ("MIT", "MIT OR Apache-2.0", "(MIT OR Apache-2.0) AND Unicode-3.0", "MIT/Apache-2.0",
                           "Apache-2.0 WITH LLVM-exception OR MIT", "Zlib OR Apache-2.0 OR MIT"):
            self.assertTrue(common.spdx_allowed(expression), expression)

    def test_refused_expressions(self):
        for expression in ("MPL-2.0", "MIT AND " + "LGPL-2.1-or-later", "Apache-2.0 WITH LLVM-exception",
                           "OFL-1.1", "LicenseRef-Proprietary", "BSD-4-Clause"):
            self.assertFalse(common.spdx_allowed(expression), expression)

    def test_parse_errors(self):
        for expression in ("", "MIT OR", "(MIT", "MIT Apache-2.0", "AND MIT"):
            with self.assertRaises(common.SpdxError):
                common.parse_spdx(expression)

    def test_copyleft_ids(self):
        self.assertTrue(common.is_copyleft_id("GPL-2.0-or-later"))
        self.assertTrue(common.is_copyleft_id("MPL-2.0"))
        self.assertFalse(common.is_copyleft_id("MIT"))


class ClassifierTests(unittest.TestCase):
    def test_chromium_header_points_at_licence_file(self):
        result = common.classify_file(body(CHROMIUM_HEADER))
        self.assertEqual((result.kind, result.spdx, result.notice), ("permissive", "BSD-3-Clause", "LICENSE file"))

    def test_bsd_clause_counts(self):
        self.assertEqual(common.classify_file(body(BSD2_HEADER)).spdx, "BSD-2-Clause")
        self.assertEqual(common.classify_file(body(BSD3_HEADER)).spdx, "BSD-3-Clause")
        self.assertEqual(common.classify_file(body(BSD3_HEADER)).notice, "header")

    def test_other_permissive_headers(self):
        mit = "# Permission is hereby granted, free of charge, to any person obtaining a copy\n"
        apache = "// Licensed under the Apache License, Version 2.0 (the \"License\");\n"
        spdx = "// " + SPDX + "MIT OR Apache-2.0\n"
        self.assertEqual(common.classify_file(body(mit)).spdx, "MIT")
        self.assertEqual(common.classify_file(body(apache)).spdx, "Apache-2.0")
        self.assertEqual(common.classify_file(body(spdx)).kind, "permissive")

    def test_copyleft_headers(self):
        self.assertEqual(common.classify_file(body(COPYLEFT_HEADER)).kind, "copyleft")
        self.assertEqual(common.classify_file(body(TRI_HEADER)).kind, "copyleft")
        self.assertEqual(common.classify_file(body("// " + SPDX + "GPL-2.0-only\n")).kind, "copyleft")
        self.assertEqual(common.classify_file(body(f"// Under the {MOZILLA} 2.0.\n")).kind, "copyleft")

    def test_dual_licence_with_copyleft_is_refused(self):
        header = CHROMIUM_HEADER + f"// Alternatively under the {GENERAL}.\n"
        self.assertEqual(common.classify_file(body(header)).kind, "copyleft")

    def test_copyleft_text_in_body_is_refused(self):
        text = body(CHROMIUM_HEADER) + "\n" * 200 + f"/* {LESSER} */\n"
        self.assertEqual(common.classify_header(text).kind, "permissive")
        self.assertEqual(common.classify_file(text).kind, "copyleft")

    def test_no_header_is_unknown_unless_a_tree_licence_covers_it(self):
        self.assertEqual(common.classify_file("int main() {}\n").kind, "unknown")
        self.assertEqual(common.classify_file("<!doctype html><p>x</p>\n", "BSD-3-Clause").notice, "tree")
        self.assertEqual(common.classify_file("// Copyright 2020 Someone\nint x;\n", "BSD-3-Clause").kind, "unknown")

    def test_header_ends_at_code(self):
        text = "int x;\n// Use of this source code is governed by a BSD-style license\n"
        self.assertEqual(common.classify_header(text).kind, "unknown")
        licence = "Copyright 2020 Example\n\nPermission is hereby granted, free of charge, to any person\n"
        self.assertEqual(common.classify_header(licence).kind, "unknown")
        self.assertEqual(common.classify_header(licence, plain=True).spdx, "MIT")


class FakeFetch:
    def __init__(self, files: dict[str, str | bytes], status: dict[str, str] | None = None):
        self.files, self.status, self.urls = files, status or {}, []

    def __call__(self, url: str) -> bytes:
        self.urls.append(url)
        parts = url.split("/")
        # The path follows the revision segment (a tag or a 40-hex commit).
        index = next(i for i, part in enumerate(parts)
                     if part in ("147.0.7727.50",) or (len(part) == 40 and all(c in "0123456789abcdef" for c in part)))
        path = "/".join(parts[index + 1:]).removesuffix("?format=TEXT")
        if path in self.status:
            raise fetch_upstream.Refused(self.status[path])
        data = self.files[path]
        raw = data.encode() if isinstance(data, str) else data
        return raw if "raw.githubusercontent.com" in url else base64.b64encode(raw)


class FetchTests(unittest.TestCase):
    def setUp(self):
        self.out = Path(tempfile.mkdtemp())
        self.addCleanup(self.cleanup)
        self.chromium = fetch_upstream.resolve_revision("147.0.7727.50")

    def cleanup(self):
        for path in self.out.rglob("*"):
            os.chmod(path, stat.S_IWRITE | stat.S_IREAD | stat.S_IEXEC)
        shutil.rmtree(self.out)

    def run_one(self, path, files, mode="save", notice_to=None, revision=None, status=None):
        fetch = FakeFetch(files, status)
        line = fetch_upstream.process(path, revision or self.chromium, self.out, mode, notice_to, fetch=fetch)
        return line, fetch

    def everything_written(self) -> str:
        return "".join(p.read_text(errors="replace") for p in self.out.rglob("*") if p.is_file())

    def test_permissive_file_is_saved_read_only_and_logged(self):
        line, _ = self.run_one("cc/a.cc", {"cc/a.cc": body(CHROMIUM_HEADER)})
        self.assertEqual(line, "147.0.7727.50/cc/a.cc: saved BSD-3-Clause (LICENSE file)")
        saved = self.out / "147.0.7727.50" / "cc" / "a.cc"
        self.assertTrue(saved.is_file())
        self.assertFalse(os.access(saved, os.W_OK))
        log = (self.out / fetch_upstream.SOURCES_NAME).read_text()
        self.assertIn("147.0.7727.50/cc/a.cc", log)
        self.assertIn("saved BSD-3-Clause", log)
        self.assertNotIn(SECRET, log)
        self.assertNotIn(SECRET, line)

    def test_copyleft_file_is_never_written_or_printed(self):
        for header in (COPYLEFT_HEADER, TRI_HEADER, CHROMIUM_HEADER + "\n" * 99 + f"// {LESSER}\n"):
            with self.subTest(header=header[:20]):
                line, _ = self.run_one("x/b.h", {"x/b.h": body(header)})
                self.assertIn("refused: copyleft", line)
                self.assertFalse((self.out / "147.0.7727.50").exists())
                self.assertNotIn(SECRET, line)
                self.assertNotIn(SECRET, self.everything_written())
                self.assertNotIn("Free Software", self.everything_written())

    def test_unknown_licence_is_refused(self):
        line, _ = self.run_one("x/c.cc", {"x/c.cc": f"int c; // {SECRET}\n"})
        self.assertIn("refused: unknown", line)
        self.assertFalse((self.out / "147.0.7727.50").exists())

    def test_classify_only_saves_nothing(self):
        line, _ = self.run_one("x/d.cc", {"x/d.cc": body(BSD2_HEADER)}, mode="classify")
        self.assertEqual(line, "147.0.7727.50/x/d.cc: classified BSD-2-Clause (header)")
        self.assertFalse((self.out / "147.0.7727.50").exists())

    def test_notice_mode_saves_the_header_only(self):
        target = self.out / "notices" / "d.txt"
        line, _ = self.run_one("x/d.cc", {"x/d.cc": body(BSD3_HEADER)}, mode="notice", notice_to=target)
        self.assertIn("notice saved BSD-3-Clause", line)
        text = target.read_text()
        self.assertTrue(text.startswith("Copyright (C) 2010 Example Inc."))
        self.assertIn("Neither the name of Example", text)
        self.assertNotIn(SECRET, text)
        self.assertNotIn("/*", text)
        self.assertFalse((self.out / "147.0.7727.50").exists())

    def test_notice_mode_refuses_copyleft(self):
        target = self.out / "notices" / "e.txt"
        line, _ = self.run_one("x/e.cc", {"x/e.cc": body(COPYLEFT_HEADER)}, mode="notice", notice_to=target)
        self.assertIn("refused", line)
        self.assertFalse(target.exists())

    def test_invalid_paths_are_refused_before_fetching(self):
        for path in ("../etc/passwd", "a/../b.cc", "/abs.cc", "a\\b.cc", ".git/config", "a b.cc"):
            with self.subTest(path=path):
                line, fetch = self.run_one(path, {})
                self.assertIn("refused: invalid path", line)
                self.assertEqual(fetch.urls, [])

    def test_wpt_revision_is_limited_to_wpt_and_uses_its_licence(self):
        wpt = fetch_upstream.resolve_revision("09d377d9")
        line, fetch = self.run_one("third_party/blink/renderer/core/a.cc", {}, revision=wpt)
        self.assertIn("refused: outside", line)
        self.assertEqual(fetch.urls, [])
        path = fetch_upstream.WPT_PREFIX + "css/a.html"
        line, _ = self.run_one(path, {path: "<!doctype html>\n<p>x</p>\n"}, revision=wpt)
        self.assertIn("saved BSD-3-Clause (tree)", line)
        self.assertTrue((self.out / "wpt-09d377d9" / path).is_file())
        # Chromium's baselines inside the WPT tree are not WPT files.
        baseline = fetch_upstream.WPT_PREFIX + "css/a-expected.txt"
        line, _ = self.run_one(baseline, {baseline: "This is a testharness.js-based test.\n"}, revision=wpt)
        self.assertIn("refused: unknown", line)
        self.assertFalse((self.out / "wpt-09d377d9" / baseline).exists())

    def test_github_revision_fetches_raw_bytes_and_uses_tree_licence(self):
        fluent = fetch_upstream.resolve_revision("fluentui-blazor-v5.2.0")
        path = "src/Core/Components/FluentButton.razor"
        line, fetch = self.run_one(path, {path: "<button>Hi</button>\n"}, revision=fluent)
        self.assertIn("saved MIT (tree)", line)
        self.assertTrue((self.out / "fluentui-blazor-v5.2.0" / path).is_file())
        self.assertNotIn("?format=TEXT", fetch.urls[0])
        self.assertIn(f"microsoft/fluentui-blazor/{fetch_upstream.FLUENT_BLAZOR_SHA}/", fetch.urls[0])
        # A headerless icons file is covered the same way; a copyleft one is not.
        icons = fetch_upstream.resolve_revision("fluentui-system-icons-acc9fdaa")
        icon = "icons/24_regular/Add.svg"
        line, _ = self.run_one(icon, {icon: '<svg xmlns="http://www.w3.org/2000/svg"/>\n'}, revision=icons)
        self.assertIn("saved MIT (tree)", line)
        line, _ = self.run_one("x/bad.svg", {"x/bad.svg": body(COPYLEFT_HEADER)}, revision=icons)
        self.assertIn("refused: copyleft", line)
        self.assertFalse((self.out / "fluentui-system-icons-acc9fdaa" / "x" / "bad.svg").exists())

    def test_github_revision_refuses_oversized_files(self):
        fluent = fetch_upstream.resolve_revision("fluentui-blazor-v5.2.0")
        line, _ = self.run_one("x/big.txt", {"x/big.txt": "x" * (fetch_upstream.MAX_BYTES + 1)}, revision=fluent)
        self.assertIn("refused: larger than 1 MB", line)

    def test_unpinned_revision_is_rejected(self):
        with self.assertRaises(SystemExit):
            fetch_upstream.resolve_revision("main")

    def test_large_and_missing_files_are_refused(self):
        line, _ = self.run_one("x/f.cc", {"x/f.cc": CHROMIUM_HEADER + "x" * (fetch_upstream.MAX_BYTES + 1)})
        self.assertIn("refused: larger than 1 MB", line)
        line, _ = self.run_one("x/g.cc", {}, status={"x/g.cc": "not found at this revision"})
        self.assertIn("refused: not found", line)

    def test_existing_file_is_not_overwritten(self):
        self.run_one("cc/a.cc", {"cc/a.cc": body(CHROMIUM_HEADER)})
        line, _ = self.run_one("cc/a.cc", {"cc/a.cc": body(CHROMIUM_HEADER)})
        self.assertIn("already present", line)
        line, _ = self.run_one("cc/a.cc", {"cc/a.cc": CHROMIUM_HEADER + "int other;\n"})
        self.assertIn("refused: a different file", line)

    def test_main_prints_one_line_per_path_and_fails_on_refusal(self):
        files = {"cc/a.cc": body(CHROMIUM_HEADER), "cc/b.cc": body(COPYLEFT_HEADER)}
        original, sleep = fetch_upstream.http_fetch, fetch_upstream.time.sleep
        fetch_upstream.http_fetch = FakeFetch(files)
        fetch_upstream.time.sleep = lambda _: None
        try:
            buffer = io.StringIO()
            with contextlib.redirect_stdout(buffer):
                code = fetch_upstream.main(["--out-dir", str(self.out), "cc/a.cc", "cc/b.cc"])
        finally:
            fetch_upstream.http_fetch, fetch_upstream.time.sleep = original, sleep
        lines = buffer.getvalue().splitlines()
        self.assertEqual(code, 1)
        self.assertEqual(len(lines), 2)
        self.assertNotIn(SECRET, buffer.getvalue())


LEDGER = """\
schema = 1

[upstream.chromium]
name = "Chromium"
url = "https://example.invalid/{revision}/{path}"
revisions = ["147.0.7727.50"]

[[notice]]
id = "chromium-147"
spdx = "BSD-3-Clause"
file = "licensing/notices/tree.txt"
description = ""

[[notice]]
id = "own"
spdx = "BSD-2-Clause"
file = "licensing/notices/own.txt"
description = "Both files carry this header."

[[source]]
id = "L0001"
upstream = "chromium"
path = "third_party/x/a.cc"
revision = "147.0.7727.50"
spdx = "BSD-3-Clause"
notice = "chromium-147"
licence_evidence = "test"
ported_to = ["crates/demo/src/a.rs"]
referenced_by = []

[[source]]
id = "L0002"
upstream = "chromium"
path = "third_party/x/b.h"
revision = "147.0.7727.50"
spdx = "BSD-2-Clause"
notice = "own"
licence_evidence = "test"
ported_to = ["crates/demo/src/b.rs"]
referenced_by = ["crates/other/src/lib.rs"]

[[source]]
id = "L0003"
upstream = "chromium"
path = "third_party/x/c.h"
revision = "147.0.7727.50"
spdx = "BSD-3-Clause"
notice = ""
licence_evidence = "test"
cited_as = ["x/old/c.h"]
referenced_by = ["crates/other/src/lib.rs"]

[[material]]
id = "M0001"
kind = "font"
name = "Example Sans"
version = "1.0"
spdx = "OFL-1.1"
notice = "crates/other/OFL.txt"
where = "`crates/other/fonts/`"
use = "Bundled, unmodified."
crates = ["crates/other"]

[[fact]]
id = "F0001"
kind = "interface"
subject = "Example service interface"
facts = ["bus name org.example.Service", "method Get"]
basis = "Names and values of a public interface."
used_by = ["crates/other/src/lib.rs"]
"""


class LedgerAndNoticeTests(unittest.TestCase):
    def setUp(self):
        self.root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.root)
        for path, text in {
            "licensing/ledger.toml": LEDGER,
            "licensing/notices/tree.txt": "Copyright The Tree Authors\nTree licence.\n",
            "licensing/notices/own.txt": "Copyright Example\nOwn licence.\n",
            "crates/demo/Cargo.toml": "[package]\n", "crates/demo/src/a.rs": "", "crates/demo/src/b.rs": "",
            "crates/other/Cargo.toml": "[package]\n", "crates/other/src/lib.rs": "", "crates/other/OFL.txt": "",
            "crates/plain/Cargo.toml": "[package]\n",
        }.items():
            (self.root / path).parent.mkdir(parents=True, exist_ok=True)
            (self.root / path).write_text(text)

    def load(self):
        return common.load_ledger(self.root / "licensing" / "ledger.toml", self.root)

    def edit(self, old, new):
        path = self.root / "licensing" / "ledger.toml"
        text = path.read_text()
        self.assertIn(old, text)
        path.write_text(text.replace(old, new, 1))

    def generate(self, *args):
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()) as err:
            code = generate_notices.main(list(args), root=self.root)
        return code, err.getvalue()

    def test_valid_ledger_loads_and_matches_citations(self):
        ledger = self.load()
        self.assertTrue(ledger.source("L0001").matches("a.cc"))
        self.assertTrue(ledger.source("L0001").matches("x/a.cc"))
        self.assertFalse(ledger.source("L0001").matches("y/a.cc"))
        self.assertTrue(ledger.source("L0003").matches("old/c.h"))
        self.assertEqual([fact.id for fact in ledger.facts], ["F0001"])
        self.assertEqual(ledger.facts[0].used_by, ["crates/other/src/lib.rs"])

    def test_validation_errors(self):
        cases = [
            ('spdx = "BSD-2-Clause"\nnotice = "own"', 'spdx = "MPL-2.0"\nnotice = "own"', "not on the allowlist"),
            ('id = "L0002"', 'id = "L0001"', "duplicate id"),
            ('revision = "147.0.7727.50"\nspdx = "BSD-2', 'revision = "146"\nspdx = "BSD-2', "not pinned"),
            ('notice = "chromium-147"\nlicence_evidence', 'notice = ""\nlicence_evidence', "needs a notice"),
            ('ported_to = ["crates/demo/src/b.rs"]', 'ported_to = ["crates/demo/src/missing.rs"]', "does not exist"),
            ('licence_evidence = "test"\nported_to = ["crates/demo/src/a.rs"]',
             'licence_evidence = ""\nported_to = ["crates/demo/src/a.rs"]', "licence_evidence is required"),
            ('id = "F0001"', 'id = "L0004"', "id must look like F0001"),
            ('kind = "interface"', 'kind = "port"', "kind must be interface or configuration or observed"),
            ('facts = ["bus name org.example.Service", "method Get"]', 'facts = []', "at least one fact"),
            ('basis = "Names and values of a public interface."', 'basis = ""', "basis is required"),
            ('used_by = ["crates/other/src/lib.rs"]', 'used_by = []', "lists no Div file"),
            ('used_by = ["crates/other/src/lib.rs"]', 'used_by = ["crates/other/src/gone.rs"]', "does not exist"),
            ('used_by = ["crates/other/src/lib.rs"]', 'used_by = ["crates/other/src/lib.rs", "crates/demo"]',
             "sorted and unique"),
        ]
        for old, new, message in cases:
            with self.subTest(message=message):
                self.setUp()
                self.edit(old, new)
                with self.assertRaises(common.LedgerError) as caught:
                    self.load()
                self.assertIn(message, str(caught.exception))

    def test_crate_notes_are_given_once_per_crate(self):
        path = self.root / "licensing" / "ledger.toml"
        block = '\n[[crate]]\npath = "crates/demo"\noutro = "Notes."\n'
        path.write_text(path.read_text() + block)
        self.assertEqual(self.load().crates["crates/demo"].outro, "Notes.")
        # A second block for the same crate, even an identical one, is refused:
        # loading kept only the last one, so a different first one was lost.
        path.write_text(path.read_text() + block)
        with self.assertRaises(common.LedgerError) as caught:
            self.load()
        self.assertIn("duplicate crate notes for crates/demo", str(caught.exception))

    def test_generation_and_check(self):
        self.assertEqual(self.generate()[0], 0)
        self.assertEqual(self.generate("--check")[0], 0)
        demo = (self.root / "crates/demo/THIRD_PARTY.md").read_text()
        self.assertIn("L0001", demo)
        self.assertIn("Tree licence.", demo)
        self.assertIn("Own licence.", demo)
        self.assertIn("Both files carry this header.", demo)
        other = (self.root / "crates/other/THIRD_PARTY.md").read_text()
        self.assertIn("Example Sans", other)
        self.assertNotIn("L0003", other)  # references need no notice
        self.assertFalse((self.root / "crates/plain/THIRD_PARTY.md").exists())
        notice = (self.root / "NOTICE").read_text()
        self.assertIn("L0002  third_party/x/b.h @ 147.0.7727.50", notice)
        self.assertIn("M0001  Example Sans 1.0: OFL-1.1", notice)
        self.assertNotIn("F0001", notice)  # facts carry no notice

    def test_check_fails_on_hand_edits_and_stale_files(self):
        self.generate()
        path = self.root / "crates/demo/THIRD_PARTY.md"
        path.write_text(path.read_text() + "edit\n")
        code, err = self.generate("--check")
        self.assertEqual(code, 1)
        self.assertIn("out of date", err)
        self.generate()
        (self.root / "crates/plain/THIRD_PARTY.md").write_text("# hand written\n")
        code, err = self.generate("--check")
        self.assertEqual(code, 1)
        self.assertIn("not produced by the ledger", err)

    RETIRED = 'retired_in = "0123456789abcdef0123456789abcdef01234567"\n'

    def retire(self, identifier, after):
        self.edit(after, after + self.RETIRED)

    def test_retired_record_without_a_div_file_passes(self):
        self.retire("L0002", 'ported_to = ["crates/demo/src/b.rs"]\nreferenced_by = ["crates/other/src/lib.rs"]\n')
        (self.root / "crates/demo/src/b.rs").unlink()
        ledger = self.load()
        self.assertTrue(ledger.source("L0002").retired)
        self.assertEqual(self.generate()[0], 0)
        self.assertEqual(self.generate("--check")[0], 0)
        demo = (self.root / "crates/demo/THIRD_PARTY.md").read_text()
        current, _, earlier = demo.partition("## Earlier versions")
        self.assertNotIn("L0002", current)
        self.assertIn("| L0002 | `third_party/x/b.h` | 147.0.7727.50 | `src/b.rs` | 0123456789ab |", earlier)
        self.assertIn("Own licence.", earlier)  # the licence's notice stays
        notice = (self.root / "NOTICE").read_text()
        self.assertIn("L0002  third_party/x/b.h @ 147.0.7727.50", notice)
        self.assertIn("ported to crates/demo/src/b.rs in earlier versions; replaced in 0123456789ab", notice)
        self.assertIn("Own licence.", notice)

    def test_a_new_record_may_list_the_file_of_a_retired_one_but_two_in_use_may_not(self):
        text = (self.root / "licensing/ledger.toml").read_text()
        start = text.index('[[source]]\nid = "L0002"')
        old = text[start:text.index("\n\n", start) + 2]
        self.retire("L0002", 'ported_to = ["crates/demo/src/b.rs"]\nreferenced_by = ["crates/other/src/lib.rs"]\n')
        new = old.replace('id = "L0002"', 'id = "L0009"')
        path = self.root / "licensing/ledger.toml"
        text = path.read_text()
        cut = text.index("[[material]]") if "[[material]]" in text else len(text)
        path.write_text(text[:cut] + new + text[cut:])
        self.assertTrue(self.load().source("L0002").retired)
        path.write_text(path.read_text().replace(self.RETIRED, "", 1))
        with self.assertRaises(common.LedgerError) as caught:
            self.load()
        self.assertIn("source L0009: third_party/x/b.h is listed twice", str(caught.exception))

    def test_a_retired_record_needs_a_commit(self):
        self.edit('ported_to = ["crates/demo/src/b.rs"]\n',
                  'ported_to = ["crates/demo/src/b.rs"]\nretired_in = "yesterday"\n')
        with self.assertRaises(common.LedgerError) as caught:
            self.load()
        self.assertIn("source L0002: retired_in must be the commit that replaced the file", str(caught.exception))


class RepositoryTests(unittest.TestCase):
    def test_repository_ledger_is_valid_and_notices_are_current(self):
        ledger = common.load_ledger()
        self.assertTrue(ledger.sources)
        with contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(generate_notices.main(["--check"]), 0)

    def test_guard_sources_carry_no_copyleft_phrase(self):
        for path in Path(common.ROOT, "tools", "licensing").glob("*.py"):
            self.assertIsNone(common.copyleft_marker(path.read_text(encoding="utf-8")), path.name)



def git(root: Path, *args: str) -> None:
    subprocess.run(["git", "-c", "user.name=test", "-c", "user.email=test@example.invalid", "-c",
                    "commit.gpgsign=false", "-c", "core.autocrlf=false", *args],
                   cwd=root, check=True, capture_output=True)


def write(root: Path, files: dict[str, str]) -> None:
    for path, text in files.items():
        (root / path).parent.mkdir(parents=True, exist_ok=True)
        (root / path).write_text(text, encoding="utf-8", newline="\n")


def run(main, *args, root):
    with contextlib.redirect_stdout(io.StringIO()) as out, contextlib.redirect_stderr(io.StringIO()) as err:
        code = main(list(args), root=root)
    return code, out.getvalue() + err.getvalue()


class CitationTests(unittest.TestCase):
    def scan(self, text, own=("divui.h",)):
        return citations.scan_text("crates/demo/src/x.rs", text, set(own), {"include/divui.h"})

    def test_port_and_reference_citations(self):
        found = self.scan("// Ported from Blink's third_party/blink/renderer/core/foo_bar.cc\n"
                          "fn a() {}\n\n\n\n\n\n// See foo_baz.h in Chromium.\n")
        self.assertEqual([(f.line, f.name, f.wording) for f in found],
                         [(1, "third_party/blink/renderer/core/foo_bar.cc", "port"), (8, "foo_baz.h", "reference")])

    def test_own_system_and_identifier_names_are_skipped(self):
        self.assertEqual(self.scan("#include <stdio.h>\n#include \"divui.h\"\n// openui.h -> divui.h\n"
                                   "// Chromium: self.h and sdk/include/a.h\n"), [])

    def test_claims_without_a_file(self):
        self.assertEqual(self.scan("// Fires nothing, as in Chromium.\n// Ported tests from Chromium.\n"), [])
        found = self.scan("// As in Blink's `Widget::UpdatePressedState`, the pressed\n")
        self.assertEqual([(f.name, f.wording) for f in found], [(None, "port")])
        # A neighbouring upstream word on the line before does not count.
        self.assertEqual(self.scan("// legacy WebKit property\n// derived from the display value\n"), [])

    def test_script_citations_need_an_upstream_word(self):
        found = self.scan("// Follows Chromium's resources/testdriver-vendor.js.\n")
        self.assertEqual([(f.name, f.wording) for f in found], [("resources/testdriver-vendor.js", "port")])
        self.assertEqual(self.scan('// Loads "app/main.js" and "build.mjs".\n'), [])

    def test_app_style_sheets_are_not_upstream(self):
        self.assertEqual(self.scan('// stylesheet!(pub cards, "src/cards.css")\n'), [])

    def test_engine_claims(self):
        found = self.scan("// Linux Blink uses the face's average width.\nfn w() {}\n")
        self.assertEqual([(f.line, f.name, f.wording) for f in found], [(1, None, "engine")])
        found = self.scan("/// A specificity, packed as Blink packs it.\n")
        self.assertEqual([f.wording for f in found], ["engine"])
        # A recording named beside it shows the behaviour; a comparison is no claim.
        self.assertEqual(self.scan("// Blink rounds the strut (`calc-v1`).\n"), [])
        self.assertEqual(self.scan("// This is similar to\n// how Blink stores nodes.\n"), [])
        # Chrome's and Skia's behaviour, and code, are not engine claims here.
        self.assertEqual(self.scan("// Chrome rounds it; Skia draws it.\nlet s = \"Blink uses\";\n"), [])
        # Tools, tests, benches and examples are left out.
        for path in ("tools/x.py", "crates/demo/tests/a.rs", "crates/demo/src/a_tests.rs", "crates/demo/benches/b.rs"):
            self.assertEqual(citations.scan_text(path, "// Blink uses it.\n", set(), set()), [])


PROVENANCE_FILES = {
    "crates/demo/src/a.rs": "// Ported from Chromium's third_party/x/a.cc.\nfn a() {}\n",
    "crates/demo/src/lib.rs": "//! This crate is ported from Blink's demo code.\n",
    "crates/other/src/lib.rs": "// See x/old/c.h in Chromium.\n",
}


class ProvenanceTests(unittest.TestCase):
    def setUp(self):
        self.root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.root, ignore_errors=True)
        write(self.root, {
            "licensing/ledger.toml": LEDGER,
            "licensing/notices/tree.txt": "Copyright The Tree Authors\nTree licence.\n",
            "licensing/notices/own.txt": "Copyright Example\nOwn licence.\n",
            "crates/demo/Cargo.toml": "[package]\n", "crates/demo/src/b.rs": "",
            "crates/other/Cargo.toml": "[package]\n", "crates/other/OFL.txt": "",
            "crates/plain/Cargo.toml": "[package]\n",
            **PROVENANCE_FILES,
        })
        git(self.root, "init", "-q")
        self.commit()

    def commit(self):
        git(self.root, "add", "-A")
        git(self.root, "commit", "-q", "--allow-empty", "-m", "state")
        return subprocess.run(["git", "rev-parse", "HEAD"], cwd=self.root, capture_output=True,
                              text=True, check=True).stdout.strip()

    def check(self, *args):
        return run(check_provenance.main, *args, root=self.root)

    def test_recorded_citations_pass(self):
        code, output = self.check()
        self.assertEqual(code, 0, output)

    def test_unrecorded_citations_fail_without_printing_content(self):
        write(self.root, {"crates/plain/src/lib.rs": f"// Ported from Blink's third_party/x/zz.cc {SECRET}\n",
                          "crates/plain/src/b.rs": "// Ported from Blink's third_party/x/b.h\n",
                          "crates/demo/src/c.rs": "// See third_party/x/c.h in Chromium.\n",
                          "crates/plain/src/d.rs": "// Mirrors Blink's painter.\n"})
        self.commit()
        code, output = self.check()
        self.assertEqual(code, 1)
        self.assertNotIn(SECRET, output)
        self.assertIn("crates/plain/src/lib.rs:1: third_party/x/zz.cc: no allowlisted ledger source", output)
        self.assertIn("crates/plain/src/b.rs:1: third_party/x/b.h: port-style wording; add the file to ported_to of L0002",
                      output)
        self.assertIn("crates/demo/src/c.rs:1: third_party/x/c.h: citation not recorded; add the file to L0003", output)
        self.assertIn("crates/plain/src/d.rs:1: <port claim without a file>: port-style wording in a file", output)

    def seed(self, *lines, approval="approved in the test"):
        listing = self.root / "list.txt"
        listing.write_text("\n".join(lines) + "\n")
        code, output = self.check("--write-baseline", str(listing), "--approval", approval)
        self.assertEqual(code, 0, output)
        listing.unlink()
        return self.commit()

    def test_baseline_counts_must_match_and_may_only_shrink(self):
        write(self.root, {"crates/plain/src/lib.rs": "// Ported from Blink's third_party/x/zz.cc\n"})
        self.commit()
        base = self.seed("P crates/plain/src/lib.rs")
        self.assertIn("P crates/plain/src/lib.rs\n", (self.root / check_provenance.BASELINE_TXT).read_text())
        self.assertEqual(self.check("--base", base)[0], 0)
        # A second citation in a baseline file is a new violation.
        write(self.root, {"crates/plain/src/lib.rs": "// Ported from Blink's third_party/x/zz.cc\n"
                                                     "// Ported from Blink's third_party/x/yy.cc\n"})
        code, output = self.check()
        self.assertIn("yy.cc: no allowlisted ledger source", output)
        # Fewer violations than listed: shrink the baseline.
        write(self.root, {"crates/plain/src/lib.rs": "fn edited() {}\n"})
        code, output = self.check()
        self.assertIn("run --shrink-baseline", output)
        self.assertEqual(self.check("--shrink-baseline")[0], 0)
        base = self.commit()
        self.assertEqual(self.check("--base", base)[0], 0)
        # Raising it again needs a new approval.
        write(self.root, {"crates/plain/src/lib.rs": "// Ported from Blink's third_party/x/zz.cc\n"})
        baseline = self.root / check_provenance.BASELINE
        baseline.write_text(baseline.read_text() + '"third_party/x/zz.cc" = 1\n')
        self.commit()
        code, output = self.check("--base", base)
        self.assertIn("without a new `approval`", output)
        baseline.write_text(baseline.read_text().replace("approved in the test", "approved again"))
        self.commit()
        code, output = self.check("--base", base)
        self.assertEqual(code, 0, output)

    def test_base_refuses_uncommitted_changes_to_tracked_files(self):
        base = self.commit()
        write(self.root, {"crates/demo/src/b.rs": "fn changed() {}\n"})
        code, output = self.check("--base", base)
        self.assertEqual(code, 1)
        self.assertIn("uncommitted changes: crates/demo/src/b.rs", output)
        self.assertNotIn("fn changed", output)
        self.assertEqual(self.check()[0], 0)  # without --base the working tree is what is checked
        write(self.root, {"crates/demo/src/new.rs": "fn untracked() {}\n"})
        self.commit()
        write(self.root, {"crates/demo/src/scratch.rs": "fn untracked() {}\n"})
        code, output = self.check("--base", base)
        self.assertEqual(code, 0, output)  # untracked files are not part of the change

    def test_plain_listing_must_match(self):
        write(self.root, {"crates/plain/src/lib.rs": "// Ported from Blink's third_party/x/zz.cc\n"})
        self.commit()
        self.seed("R crates/plain/src/lib.rs")
        (self.root / check_provenance.BASELINE_TXT).write_text("P crates/plain/src/lib.rs\n")
        self.assertIn("does not match", self.check()[1])

    def test_new_entries_need_an_approval(self):
        write(self.root, {"crates/plain/src/lib.rs": "// Ported from Blink's third_party/x/zz.cc\n",
                          "crates/plain/src/two.rs": "// Ported from Blink's third_party/x/yy.cc\n"})
        self.commit()
        base = self.seed("P crates/plain/src/lib.rs")
        self.seed("P crates/plain/src/lib.rs", "R crates/plain/src/two.rs")
        baseline = self.root / check_provenance.BASELINE
        entry = baseline.read_text().split("[[file]]")[2]
        baseline.write_text(baseline.read_text().replace(
            entry, entry.replace('approval = "approved in the test"\n', "")))
        self.commit()
        self.assertIn("two.rs: added to or raised", self.check("--base", base)[1])
        self.seed("P crates/plain/src/lib.rs", "R crates/plain/src/two.rs", approval="split, approved in #1")
        self.assertEqual(self.check("--base", base)[0], 0)

    def test_class_r_files_change_only_by_replacement_or_additions(self):
        lines = "".join(f"let value_number_{i} = compute_something({i});\n" for i in range(30))
        cited = "// Ported from Blink's third_party/x/zz.cc\n"
        write(self.root, {"crates/plain/src/lib.rs": cited + lines, "crates/plain/src/p.rs": cited + lines})
        self.commit()
        base = self.seed("R crates/plain/src/lib.rs", "P crates/plain/src/p.rs")
        # Additions are allowed; P files may be edited.
        write(self.root, {"crates/plain/src/lib.rs": cited + lines + "let added_field = 1;\n",
                          "crates/plain/src/p.rs": cited + lines.replace("(3)", "(4)")})
        self.commit()
        self.assertEqual(self.check("--base", base)[0], 0)
        # Changing a line is not.
        write(self.root, {"crates/plain/src/lib.rs": cited + lines.replace("(3)", "(4)")})
        self.commit()
        self.assertIn("class R files change only by", self.check("--base", base)[1])
        # Nor is adding a citation, even one the ledger lists.
        write(self.root, {"crates/plain/src/lib.rs": cited + lines + "// See third_party/x/c.h in Chromium.\n"})
        self.commit()
        self.assertIn("adds an upstream citation to a class R file", self.check("--base", base)[1])
        # A replacement must drop the old citation lines.
        write(self.root, {"crates/plain/src/lib.rs": cited + "fn written_from_the_specification() {}\n"})
        self.commit()
        self.assertIn("keeps old citation lines", self.check("--base", base)[1])
        # A whole-file replacement with no violations, the baseline shrunk.
        write(self.root, {"crates/plain/src/lib.rs": "fn written_from_the_specification() -> u32 { 7 }\n"})
        self.check("--shrink-baseline")
        self.commit()
        code, output = self.check("--base", base)
        self.assertEqual(code, 0, output)
        # Deleting a class R file is allowed too, with the baseline shrunk.
        (self.root / "crates/plain/src/lib.rs").unlink()
        self.assertIn("not tracked", self.commit() and self.check()[1])
        self.check("--shrink-baseline")
        self.commit()
        self.assertEqual(self.check("--base", base)[0], 0)

    def ledger_edit(self, old, new):
        path = self.root / "licensing/ledger.toml"
        text = path.read_text()
        self.assertIn(old, text)
        path.write_text(text.replace(old, new, 1))

    def test_a_retired_record_whose_file_comes_back_fails(self):
        self.ledger_edit('ported_to = ["crates/demo/src/a.rs"]\nreferenced_by = []\n',
                         'ported_to = ["crates/demo/src/a.rs"]\nreferenced_by = []\n'
                         'retired_in = "0123456789abcdef0123456789abcdef01234567"\n')
        write(self.root, {"crates/demo/src/a.rs": "fn written_from_the_specification() {}\n"})
        self.commit()
        code, output = self.check()
        self.assertEqual(code, 0, output)
        # The upstream file comes back into Div: cited again.
        write(self.root, {"crates/demo/src/a.rs": "// Ported from Chromium's third_party/x/a.cc.\nfn a() {}\n"})
        self.commit()
        code, output = self.check()
        self.assertEqual(code, 1)
        self.assertIn("crates/demo/src/a.rs:1: third_party/x/a.cc: L0001 was retired in 0123456789ab; "
                      "a new use needs a new record", output)
        # Or listed again by the retired record itself.
        write(self.root, {"crates/demo/src/a.rs": "fn written_from_the_specification() {}\n"})
        self.ledger_edit('ported_to = ["crates/demo/src/a.rs"]\nreferenced_by = []\nretired_in',
                         'ported_to = ["crates/demo/src/a.rs"]\nreferenced_by = ["crates/demo/src/lib.rs"]\nretired_in')
        self.commit()
        self.assertIn("licensing/ledger.toml: L0001: a retired record keeps its text; only retired_in is added "
                      "(referenced_by changed)", self.check("--base", "HEAD~1")[1])

    def test_a_deleted_record_fails(self):
        base = self.commit()
        ledger = (self.root / "licensing/ledger.toml").read_text()
        start = ledger.index('[[source]]\nid = "L0003"')
        end = ledger.index("[[material]]")
        (self.root / "licensing/ledger.toml").write_text(ledger[:start] + ledger[end:])
        write(self.root, {"crates/other/src/lib.rs": "fn own() {}\n"})
        self.commit()
        code, output = self.check("--base", base)
        self.assertEqual(code, 1)
        self.assertIn("licensing/ledger.toml: L0003 was removed; records are never deleted. Set retired_in "
                      "on it instead", output)

    def test_retiring_a_record_changes_nothing_else(self):
        base = self.commit()
        self.ledger_edit('path = "third_party/x/a.cc"\n', 'path = "third_party/x/a2.cc"\n')
        self.ledger_edit('ported_to = ["crates/demo/src/a.rs"]\nreferenced_by = []\n',
                         'ported_to = ["crates/demo/src/a.rs"]\nreferenced_by = []\n'
                         'retired_in = "0123456789abcdef0123456789abcdef01234567"\n')
        write(self.root, {"crates/demo/src/a.rs": "fn written_from_the_specification() {}\n"})
        self.commit()
        self.assertIn("licensing/ledger.toml: L0001: a retired record keeps its text; only retired_in is added "
                      "(path changed)", self.check("--base", base)[1])
        self.ledger_edit('path = "third_party/x/a2.cc"\n', 'path = "third_party/x/a.cc"\n')
        retired = self.commit()
        code, output = self.check("--base", base)
        self.assertEqual(code, 0, output)
        # Once retired, a record does not change.
        self.ledger_edit('retired_in = "0123456789abcdef0123456789abcdef01234567"',
                         'retired_in = "fedcba9876543210fedcba9876543210fedcba98"')
        self.commit()
        self.assertIn("L0001: a retired record keeps its text; only retired_in is added (retired_in changed)",
                      self.check("--base", retired)[1])

    def test_copyleft_grants_fail_and_mentions_do_not(self):
        write(self.root, {"tools/describe.py": f'"""Classifies headers that name the {GENERAL}."""\n'})
        self.commit()
        self.assertEqual(self.check()[0], 0)
        write(self.root, {"tools/grant.c": COPYLEFT_HEADER + "int f;\n",
                          "tools/spdx.py": "# " + SPDX + "GPL-2.0-only\n"})
        self.commit()
        code, output = self.check()
        self.assertIn("tools/grant.c:1: copyleft header (LGPL)", output)
        self.assertIn("tools/spdx.py:1: copyleft header (GPL-2.0-only)", output)

    def test_kept_share(self):
        old = b"".join(b"line with enough letters number %d\n" % i for i in range(10))
        self.assertEqual(check_provenance.kept_share(old, old), 1.0)
        self.assertEqual(check_provenance.kept_share(old, b"something else entirely here\n"), 0.0)
        # Order does not matter: reordered lines are kept lines.
        reordered = b"".join(reversed(old.splitlines(keepends=True)))
        self.assertEqual(check_provenance.kept_share(old, reordered), 1.0)

    # The rules below follow a class R file's lines wherever they go.

    LINES = "".join(f"let value_number_{i} = compute_something({i});\n" for i in range(30))

    def class_r_file(self):
        write(self.root, {"crates/plain/src/lib.rs": self.LINES})
        self.commit()
        return self.seed("R crates/plain/src/lib.rs")

    def test_seeding_records_the_origin_of_class_r_files(self):
        self.class_r_file()
        origins = (self.root / check_provenance.ORIGINS).read_text(encoding="utf-8")
        self.assertIn("crates/plain/src/lib.rs\t", origins)
        self.assertNotIn("compute_something", origins)  # line fingerprints, never content
        self.assertEqual(len(check_provenance.read_origins(self.root)["crates/plain/src/lib.rs"]), 30)

    def test_moving_a_class_r_file_is_checked(self):
        for target in ("crates/plain/src/moved.rs", "docs/notes/moved.txt"):
            with self.subTest(target=target):
                base = self.class_r_file()
                (self.root / target).parent.mkdir(parents=True, exist_ok=True)
                git(self.root, "mv", "crates/plain/src/lib.rs", target)
                self.check("--shrink-baseline")
                self.commit()
                code, output = self.check("--base", base)
                self.assertEqual(code, 1)
                self.assertIn(f"crates/plain/src/lib.rs: 100% of the substantive lines this class R file had when it "
                              f"entered the baseline are in changed files ({target})", output)
                self.assertNotIn("compute_something", output)
                git(self.root, "reset", "-q", "--hard", base)

    def test_splitting_a_class_r_file_is_checked(self):
        base = self.class_r_file()
        lines = self.LINES.splitlines(keepends=True)
        write(self.root, {"crates/plain/src/lib.rs": "".join(lines[:15]) + "mod half;\n",
                          "crates/plain/src/half.rs": "".join(lines[15:])})
        self.commit()
        output = self.check("--base", base)[1]
        self.assertIn("crates/plain/src/lib.rs: 100% of the substantive lines", output)
        self.assertIn("(crates/plain/src/half.rs, crates/plain/src/lib.rs)", output)

    def test_copying_class_r_lines_into_another_file_is_checked(self):
        base = self.class_r_file()
        write(self.root, {"crates/plain/src/copy.rs": "".join(self.LINES.splitlines(keepends=True)[:6])})
        self.commit()
        self.assertIn("crates/plain/src/lib.rs: 20% of the substantive lines", self.check("--base", base)[1])

    def test_common_lines_are_not_taken_for_copies(self):
        common = "".join(f"use crate::shared::module_number_{i};\n" for i in range(6))
        write(self.root, {"crates/plain/src/other.rs": common})
        self.commit()
        write(self.root, {"crates/plain/src/lib.rs": common + self.LINES})
        self.commit()
        base = self.seed("R crates/plain/src/lib.rs")
        write(self.root, {"crates/plain/src/new.rs": common + "fn own_code_written_here() {}\n"})
        self.commit()
        code, output = self.check("--base", base)
        self.assertEqual(code, 0, output)
        # Moving the file still counts every line.
        git(self.root, "mv", "crates/plain/src/lib.rs", "crates/plain/src/moved.rs")
        self.check("--shrink-baseline")
        self.commit()
        self.assertIn("crates/plain/src/lib.rs: 83% of the substantive lines", self.check("--base", base)[1])

    def test_deleted_class_r_content_cannot_come_back_later(self):
        self.class_r_file()
        (self.root / "crates/plain/src/lib.rs").unlink()
        self.check("--shrink-baseline")
        deleted = self.commit()
        self.assertIn("crates/plain/src/lib.rs\t", (self.root / check_provenance.ORIGINS).read_text())
        write(self.root, {"crates/plain/src/lib.rs": self.LINES})
        self.commit()
        self.assertIn("crates/plain/src/lib.rs: 100% of the substantive lines",
                      self.check("--base", deleted)[1])

    def test_reordered_lines_count_as_kept(self):
        base = self.class_r_file()
        write(self.root, {"crates/plain/src/lib.rs": "".join(reversed(self.LINES.splitlines(keepends=True)))})
        self.commit()
        output = self.check("--base", base)[1]
        self.assertIn("keeps 100% of the substantive lines", output)

    def test_two_pull_requests_cannot_launder_a_file(self):
        self.class_r_file()
        padding = "".join(f"let padding_line_number_{i} = own_value({i});\n" for i in range(300))
        write(self.root, {"crates/plain/src/lib.rs": self.LINES + padding})
        padded = self.commit()  # the first pull request adds lines only
        self.assertEqual(self.check("--base", f"{padded}~1")[0], 0)
        write(self.root, {"crates/plain/src/lib.rs": self.LINES.replace("(3)", "(4)")})
        self.commit()  # the second removes the padding: about 9% of the padded file
        output = self.check("--base", padded)[1]
        self.assertNotIn("removes or changes lines and keeps", output)
        self.assertIn("crates/plain/src/lib.rs: 97% of the substantive lines this class R file had", output)

    def test_origins_may_only_grow(self):
        base = self.class_r_file()
        origins = self.root / check_provenance.ORIGINS
        origins.write_text(origins.read_text().replace("\t", "\tffffffffffff,", 1))
        self.commit()
        self.assertIn(f"{check_provenance.ORIGINS}: the record of crates/plain/src/lib.rs changed",
                      self.check("--base", base)[1])
        origins.write_text(check_provenance.ORIGINS_GRAMMAR)
        self.commit()
        self.assertIn(f"{check_provenance.ORIGINS}: the record of crates/plain/src/lib.rs was removed",
                      self.check("--base", base)[1])

    def test_new_class_r_entries_need_an_origin(self):
        write(self.root, {"crates/plain/src/lib.rs": self.LINES})
        base = self.commit()
        self.seed("R crates/plain/src/lib.rs")
        (self.root / check_provenance.ORIGINS).unlink()
        self.commit()
        self.assertIn("crates/plain/src/lib.rs: a new class R entry needs its origin recorded",
                      self.check("--base", base)[1])

    def approve(self, path, change, **fields):
        row = {"path": path, "change": change, "approved_by": "the project owner", "date": "2026-12-25",
               "record": "https://github.com/build-with-div/div/pull/1", **fields}
        body = "".join(f"{key} = {check_provenance._quote(value)}\n" for key, value in row.items())
        approvals = self.root / check_provenance.APPROVALS
        text = approvals.read_text(encoding="utf-8") if approvals.is_file() else "schema = 1\n"
        approvals.write_text(text + "\n[[approval]]\n" + body, encoding="utf-8")

    def leave_baseline(self):
        baseline = self.root / check_provenance.BASELINE
        baseline.write_text(baseline.read_text().split("[[file]]")[0].rstrip() + "\n")
        (self.root / check_provenance.BASELINE_TXT).write_text(check_provenance.BASELINE_TXT_GRAMMAR)

    def test_files_that_left_the_baseline_are_measured_on_every_run(self):
        # A file that left the baseline under an older rule, or by a route the
        # ratchet did not see, is measured against its origin on every run,
        # with or without --base: at most 10% of the lines it had when it
        # entered, in any order, unless a keep, exception or remove row admits it.
        self.class_r_file()
        reordered = "".join(reversed(self.LINES.splitlines(keepends=True)[:4]))
        new = "".join(f"let fresh_value_{i} = new_calculation({i});\n" for i in range(40))
        write(self.root, {"crates/plain/src/lib.rs": reordered + new})
        self.leave_baseline()
        self.commit()
        code, output = self.check()  # 4 of 30 lines, out of order: 13%
        self.assertEqual(code, 1, output)
        self.assertIn("crates/plain/src/lib.rs: has left the baseline but holds 13% of the substantive lines it "
                      "had when it entered", output)
        self.assertNotIn("compute_something", output)
        write(self.root, {"crates/plain/src/lib.rs": reordered[: reordered.index("\n") + 1] + new})
        self.commit()
        self.assertEqual(self.check()[0], 0)  # 1 of 30 lines: 3%
        write(self.root, {"crates/plain/src/lib.rs": reordered + new})
        self.approve("crates/plain/src/lib.rs", "remove")
        self.commit()
        self.assertEqual(self.check()[0], 0)  # a remove row admits it
        (self.root / "crates/plain/src/lib.rs").unlink()
        (self.root / check_provenance.APPROVALS).unlink()
        self.commit()
        self.assertEqual(self.check()[0], 0)  # a deleted file holds nothing

    def test_origins_of_files_that_left_earlier_can_be_recorded_from_a_revision(self):
        # A file that left the baseline before origins were recorded is outside
        # the every-run measure until its origin is recorded from a revision at
        # which it was a class R entry. Only fingerprints are written.
        entered = self.class_r_file()
        reordered = "".join(reversed(self.LINES.splitlines(keepends=True)[:4]))
        new = "".join(f"let fresh_value_{i} = new_calculation({i});\n" for i in range(40))
        write(self.root, {"crates/plain/src/lib.rs": reordered + new})
        self.leave_baseline()
        (self.root / check_provenance.ORIGINS).write_text(check_provenance.ORIGINS_GRAMMAR)
        self.commit()
        self.assertEqual(self.check()[0], 0)  # no origin recorded: not measured
        code, output = self.check("--fingerprint-at", f"{entered}~1", "crates/plain/src/lib.rs")
        self.assertEqual(code, 1)  # at that revision the file was not a class R entry
        self.assertIn("not a class R entry of the baseline at", output)
        code, output = self.check("--fingerprint-at", entered, "crates/plain/src/lib.rs")
        self.assertEqual(code, 0, output)
        self.assertIn("1 origins recorded", output)
        self.assertNotIn("compute_something", (self.root / check_provenance.ORIGINS).read_text())
        self.assertEqual(len(check_provenance.read_origins(self.root)["crates/plain/src/lib.rs"]), 30)
        self.commit()
        self.assertIn("crates/plain/src/lib.rs: has left the baseline but holds 13%", self.check()[1])
        code, output = self.check("--fingerprint-at", entered, "crates/plain/src/lib.rs")
        self.assertEqual(code, 1)  # records only grow
        self.assertIn("already has an origin record", output)

    def test_class_r_entries_leave_only_with_a_structured_approval(self):
        base = self.class_r_file()
        baseline, plain = self.root / check_provenance.BASELINE, self.root / check_provenance.BASELINE_TXT
        kept, kept_plain = baseline.read_text(), plain.read_text()
        baseline.write_text(kept.split("[[file]]")[0].rstrip() + "\n")
        (self.root / check_provenance.BASELINE_TXT).write_text(check_provenance.BASELINE_TXT_GRAMMAR)
        self.commit()
        self.assertIn("crates/plain/src/lib.rs: a class R entry leaves the baseline while the file keeps its lines; "
                      "that needs a structured approval", self.check("--base", base)[1])
        self.approve("crates/plain/src/lib.rs", "remove", approved_by="")
        self.commit()
        self.assertIn("approved_by", self.check("--base", base)[1])
        (self.root / check_provenance.APPROVALS).unlink()
        self.approve("crates/plain/src/lib.rs", "remove")
        approved = self.commit()
        code, output = self.check("--base", base)
        self.assertEqual(code, 0, output)
        # An approval is used once: in the pull request that adds it.
        baseline.write_text(kept)
        plain.write_text(kept_plain)
        self.commit()
        self.assertEqual(self.check("--base", approved)[0], 0)
        later = self.commit()
        baseline.write_text(kept.split("[[file]]")[0].rstrip() + "\n")
        (self.root / check_provenance.BASELINE_TXT).write_text(check_provenance.BASELINE_TXT_GRAMMAR)
        self.commit()
        self.assertIn("needs a structured approval", self.check("--base", later)[1])
        # Approvals are append-only.
        (self.root / check_provenance.APPROVALS).write_text("schema = 1\n")
        self.commit()
        self.assertIn(f"{check_provenance.APPROVALS}: approvals may only be added", self.check("--base", later)[1])

    def test_a_replaced_file_leaves_the_baseline_without_an_approval(self):
        base = self.class_r_file()
        write(self.root, {"crates/plain/src/lib.rs": "fn written_from_the_specification() -> u32 { 7 }\n"})
        self.commit()
        self.assertEqual(self.check("--base", base)[0], 0)
        replaced = self.commit()
        baseline = self.root / check_provenance.BASELINE
        baseline.write_text(baseline.read_text().split("[[file]]")[0].rstrip() + "\n")
        (self.root / check_provenance.BASELINE_TXT).write_text(check_provenance.BASELINE_TXT_GRAMMAR)
        self.commit()
        code, output = self.check("--base", replaced)
        self.assertEqual(code, 0, output)

    def test_a_keep_row_without_an_interface_list_is_refused(self):
        base = self.class_r_file()
        lines = self.LINES.splitlines(keepends=True)
        reordered = [lines[i] for i in reversed(range(18))]  # 60% of the file, out of order
        write(self.root, {"crates/plain/src/lib.rs": "fn written_from_the_specification() {}\n" + "".join(reordered)})
        self.approve("crates/plain/src/lib.rs", "keep", **self.KEEP)
        self.commit()
        code, output = self.check("--base", base)
        self.assertEqual(code, 1)
        self.assertIn("crates/plain/src/lib.rs: keeps 60% of its substantive lines in any order (3% in order); "
                      "0% are on its interface list; the rest is 60% in any order (3% in order)", output)
        self.assertIn("a keep row names its interface list, "
                      'interfaces = "licensing/interfaces/crates/plain/src/lib.rs.txt"', output)
        self.assertIn("class R files change only by", output)
        # The stated rest is compared with the measured one, list or not.
        self.assertIn("crates/plain/src/lib.rs: the keep row states rest = 0, the measured rest is 60%", output)

    def test_a_keep_approval_does_not_accept_lines_kept_in_order(self):
        self.class_r_file()
        padding = "".join(f"let padding_line_number_{i} = own_value({i});\n" for i in range(300))
        write(self.root, {"crates/plain/src/lib.rs": self.LINES + padding})
        padded = self.commit()
        write(self.root, {"crates/plain/src/lib.rs": self.LINES.replace("(3)", "(4)")})
        self.approve("crates/plain/src/lib.rs", "keep", **self.KEEP)
        self.commit()
        self.assertIn("crates/plain/src/lib.rs: 97% of the substantive lines this class R file had",
                      self.check("--base", padded)[1])

    KEEP = {"reason": "names and declarations that other code uses", "forced": "0", "names": "13", "rest": "0"}
    PATH = "crates/plain/src/lib.rs"
    LIST = "licensing/interfaces/crates/plain/src/lib.rs.txt"
    DECLARATIONS = (["#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]", "pub enum AlignmentBaselineKind {"]
                    + [f"    AlignmentVariantNumber{i}," for i in range(20)]
                    + ["}", "pub fn compute_alignment_for_value(value: u32) -> AlignmentBaselineKind {"])
    BODY = [f"    let computed_value_number_{i} = value + {i};" for i in range(77)]

    def interface_file(self):
        """A class R file of 100 substantive lines: 23 declarations, 77 body lines."""
        write(self.root, {self.PATH: "\n".join(self.DECLARATIONS + self.BODY + ["    unreachable!()", "}"]) + "\n"})
        self.commit()
        return self.seed(f"R {self.PATH}")

    def rewrite(self, kept_body=0, extra=()):
        own = [f"    let own_specification_step_{i} = value * {i} + 7;" for i in range(40)]
        write(self.root, {self.PATH: "\n".join(self.DECLARATIONS + own + self.BODY[:kept_body] + list(extra)
                                                + ["    unreachable!()", "}"]) + "\n"})

    def keep_with_list(self, entries, **fields):
        write(self.root, {self.LIST: "".join(line + "\n" for line in entries)})
        self.approve(self.PATH, "keep", **{**self.KEEP, "names": "23", "interfaces": self.LIST, **fields})

    def leave_baseline(self):
        baseline = self.root / check_provenance.BASELINE
        baseline.write_text(baseline.read_text().split("[[file]]")[0].rstrip() + "\n")
        (self.root / check_provenance.BASELINE_TXT).write_text(check_provenance.BASELINE_TXT_GRAMMAR)

    def test_an_interface_list_takes_declarations_kept_in_order_out_of_the_counts(self):
        base = self.interface_file()
        self.rewrite()
        self.approve(self.PATH, "keep", **self.KEEP)
        self.commit()
        output = self.check("--base", base)[1]
        # Without a list, declarations in their old order count as kept in order.
        self.assertIn(f"{self.PATH}: keeps 23% of its substantive lines in any order (23% in order); 0% are on "
                      f"its interface list; the rest is 23% in any order (23% in order)", output)
        self.assertIn("class R files change only by", output)
        (self.root / check_provenance.APPROVALS).unlink()
        self.keep_with_list(line.strip() for line in self.DECLARATIONS if line != "}")
        self.leave_baseline()
        self.commit()
        code, output = self.check("--base", base)
        self.assertEqual(code, 0, output)
        self.assertIn(f"{self.PATH}: keeps 23% of its substantive lines in any order (23% in order); 23% are on "
                      f"its interface list; the rest is 0% in any order (0% in order)", output)

    def commit_on(self, day):
        stamp = f"{day}T12:00:00+00:00"
        git(self.root, "add", "-A")
        subprocess.run(["git", "-c", "user.name=test", "-c", "user.email=test@example.invalid", "-c",
                        "commit.gpgsign=false", "commit", "-q", "--allow-empty", "-m", "state"], cwd=self.root,
                       check=True, capture_output=True,
                       env={**os.environ, "GIT_COMMITTER_DATE": stamp, "GIT_AUTHOR_DATE": stamp})
        return subprocess.run(["git", "rev-parse", "HEAD"], cwd=self.root, capture_output=True,
                              text=True, check=True).stdout.strip()

    def left_on(self, day, kept_body=0):
        """The class R file is rewritten and leaves the baseline on `day`,
        keeping its 23 declarations: 23% of its origin, in its order."""
        self.interface_file()
        self.rewrite(kept_body=kept_body)
        self.leave_baseline()
        return self.commit_on(day)

    def admit_later(self, day, **fields):
        self.keep_with_list((line.strip() for line in self.DECLARATIONS if line != "}"),
                            admitted_later=day, **fields)

    def test_a_file_that_left_before_the_every_run_measure_may_be_admitted_later_by_a_keep_row(self):
        base = self.left_on("2026-12-25")
        code, output = self.check()
        self.assertEqual(code, 1)
        self.assertIn(f"{self.PATH}: has left the baseline but holds 23%", output)
        self.admit_later("2026-12-25", record="#216")
        self.commit()
        code, output = self.check("--base", base)
        self.assertEqual(code, 0, output)
        self.assertIn(f"{self.PATH}: keeps 23% of its substantive lines in any order (23% in order); 23% are on "
                      f"its interface list; the rest is 0% in any order (0% in order)", output)
        self.assertEqual(self.check()[0], 0)  # admitted: no longer reported on every run

    def test_a_row_admitted_later_fails_in_a_shallow_clone_and_says_history_is_missing(self):
        base = self.left_on("2026-12-25")
        self.admit_later("2026-12-25", record="#216")
        self.commit()
        self.assertEqual(self.check("--base", base)[0], 0)
        shallow = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, shallow, ignore_errors=True)
        subprocess.run(["git", "clone", "-q", "--depth", "2", self.root.as_uri(), str(shallow / "clone")],
                       check=True, capture_output=True)
        code, output = run(check_provenance.main, "--base", base, root=shallow / "clone")
        self.assertEqual(code, 1, output)
        self.assertIn(f"{self.PATH}: admitted_later: history is missing; this clone is shallow", output)
        self.assertIn("git fetch --unshallow", output)

    def test_a_row_admitted_later_states_the_date_the_file_left(self):
        base = self.left_on("2026-12-24")
        self.admit_later("2026-12-25")
        self.commit()
        self.assertIn(f"{self.PATH}: the keep row states admitted_later = 2026-12-25; the file left the baseline "
                      f"on 2026-12-24", self.check("--base", base)[1])

    def test_a_file_that_leaves_from_the_every_run_measure_on_is_not_admitted_later(self):
        base = self.left_on("2026-12-26")
        self.admit_later("2026-12-26")
        self.commit()
        code, output = self.check("--base", base)
        self.assertEqual(code, 1)
        self.assertIn(f"{self.PATH}: left the baseline on 2026-12-26; only files that left before 2026-12-26 may be "
                      f"admitted later", output)

    def test_a_file_admitted_later_still_keeps_at_most_ten_percent_beyond_its_list(self):
        base = self.left_on("2026-12-25", kept_body=11)
        self.admit_later("2026-12-25", rest="11")
        self.commit()
        code, output = self.check("--base", base)
        self.assertEqual(code, 1)
        self.assertIn("rest is 11; it may be at most 10%", output)
        self.assertIn(f"{self.PATH}: the rest beyond its interface list is 11% in any order and 11% in order", output)

    def test_only_a_keep_row_without_an_earlier_row_is_admitted_later(self):
        base = self.left_on("2026-12-25")
        self.approve(self.PATH, "exception", admitted_later="2026-12-25")
        self.commit()
        self.assertIn("only a keep row is admitted later", self.check("--base", base)[1])
        (self.root / check_provenance.APPROVALS).unlink()
        self.approve(self.PATH, "remove")
        base = self.commit()
        self.admit_later("2026-12-25")
        self.commit()
        self.assertIn(f"{self.PATH}: admitted_later is for a file with no earlier row", self.check("--base", base)[1])

    def left_without_origin(self, day):
        """As left_on, then the origin record is gone at the base (it was never recorded)."""
        self.left_on(day)
        removal = subprocess.run(["git", "rev-parse", "HEAD"], cwd=self.root, capture_output=True, text=True,
                                 check=True).stdout.strip()
        (self.root / check_provenance.ORIGINS).write_text(check_provenance.ORIGINS_GRAMMAR)
        return removal, self.commit()

    def test_the_origin_may_come_with_the_row_when_it_is_the_file_before_it_left(self):
        removal, base = self.left_without_origin("2026-12-25")
        code, output = self.check("--fingerprint-at", f"{removal}~1", self.PATH)
        self.assertEqual(code, 0, output)
        self.admit_later("2026-12-25")
        self.commit()
        code, output = self.check("--base", base)
        self.assertEqual(code, 0, output)
        self.assertIn(f"{self.PATH}: keeps 23% of its substantive lines in any order", output)

    def test_an_origin_that_is_not_the_file_before_it_left_is_refused(self):
        removal, base = self.left_without_origin("2026-12-25")
        rewritten = (self.root / self.PATH).read_bytes()
        (self.root / check_provenance.ORIGINS).write_text(check_provenance.render_origins(
            {self.PATH: check_provenance.fingerprint_list(rewritten)}), encoding="utf-8", newline="\n")
        self.admit_later("2026-12-25")
        self.commit()
        code, output = self.check("--base", base)
        self.assertEqual(code, 1)
        self.assertIn(f"{self.PATH}: its record in {check_provenance.ORIGINS} is not the file as it was before "
                      f"{removal[:12]}", output)

    def test_a_keep_row_without_admitted_later_still_needs_a_class_r_entry(self):
        base = self.left_on("2026-12-25")
        self.keep_with_list(line.strip() for line in self.DECLARATIONS if line != "}")
        self.commit()
        self.assertIn(f"{self.PATH}: a keep or exception row admits a class R entry of the base's baseline",
                      self.check("--base", base)[1])

    def test_the_rest_beyond_the_list_is_at_most_ten_percent(self):
        base = self.interface_file()
        self.rewrite(kept_body=11)
        self.keep_with_list((line.strip() for line in self.DECLARATIONS if line != "}"), rest="11")
        self.commit()
        output = self.check("--base", base)[1]
        self.assertIn("rest is 11; it may be at most 10%", output)
        self.assertIn(f"{self.PATH}: the rest beyond its interface list is 11% in any order and 11% in order; "
                      f"each may be at most 10%", output)
        self.rewrite(kept_body=10)
        (self.root / check_provenance.APPROVALS).unlink()
        self.keep_with_list((line.strip() for line in self.DECLARATIONS if line != "}"), rest="10")
        self.commit()
        code, output = self.check("--base", base)
        self.assertEqual(code, 0, output)
        # The row may not state less than the tool measures.
        (self.root / check_provenance.APPROVALS).unlink()
        self.keep_with_list((line.strip() for line in self.DECLARATIONS if line != "}"), rest="2")
        self.commit()
        self.assertIn(f"{self.PATH}: the keep row states rest = 2, the measured rest is 10%",
                      self.check("--base", base)[1])

    def test_an_interface_list_holds_declaration_lines_of_the_new_file_only(self):
        base = self.interface_file()
        self.rewrite(extra=["    let computed_alignment_result = value;",
                            "    let alignment_names = [",
                            "        first_alignment_value, second_alignment_value,",
                            "    ];",
                            "    // AlignmentBaselineKind values follow their numbers",
                            "    let described_variants = \"",
                            "    AlignmentVariantNumberNinety,",
                            "    \";"])
        declarations = [line.strip() for line in self.DECLARATIONS if line != "}"]
        self.keep_with_list(declarations + [
            "let never_written_alignment_value = value;",          # 24: not in the file
            "let computed_alignment_result = value;",              # 25: a body line
            "first_alignment_value, second_alignment_value,",      # 26: names only, in a body
            "// AlignmentBaselineKind values follow their numbers",  # 27: a comment
            "AlignmentVariantNumberNinety,",                       # 28: names only, in a string
            "AlignmentVariantNumber3,",                            # 29: listed twice, declared once
            "pub fn padding_declaration_never_written(value: u32);",  # 30: padding
            "pub const MAXIMUM_ALIGNMENT_DEPTH: usize = 512;",     # 31: a number
            "pub fn checked_alignment(value: u32) -> u32 { value / other }",  # 32: an operator
        ])
        self.commit()
        output = self.check("--base", base)[1]
        self.assertIn(f"{self.LIST}:24: does not occur in {self.PATH}", output)
        for number in (25, 26, 28):
            self.assertIn(f"{self.LIST}:{number}: occurs only in a body, a comment, a string or another place that "
                          f"is not a declaration in {self.PATH}", output)
        for number in (27, 31, 32):
            self.assertIn(f"{self.LIST}:{number}: holds more than names, keywords and the punctuation of "
                          f"declarations", output)
        self.assertIn(f"{self.LIST}:29: does not occur in {self.PATH}", output)
        self.assertIn(f"{self.LIST}:30: does not occur in {self.PATH}", output)
        self.assertIn("class R files change only by", output)

    def test_an_interface_list_needs_a_keep_row_that_names_it(self):
        base = self.interface_file()
        self.rewrite()
        write(self.root, {self.LIST: "pub enum AlignmentBaselineKind {\n"})
        self.approve(self.PATH, "keep", **self.KEEP)
        self.commit()
        self.assertIn(f"{self.LIST}: an interface list needs a keep or exception row in "
                      f"{check_provenance.APPROVALS} that names it", self.check("--base", base)[1])
        (self.root / check_provenance.APPROVALS).unlink()
        self.approve(self.PATH, "remove", interfaces=self.LIST)
        self.commit()
        self.assertIn("only a keep or exception row names an interface list", self.check("--base", base)[1])

    def test_a_keep_row_gives_its_reason_and_shares(self):
        base = self.interface_file()
        self.rewrite()
        self.approve(self.PATH, "keep", forced="0", names="23")
        self.commit()
        output = self.check("--base", base)[1]
        self.assertIn("a keep row gives its reason", output)
        self.assertIn("a keep row gives rest, the measured share in percent", output)
        (self.root / check_provenance.APPROVALS).unlink()
        self.keep_with_list(["pub enum AlignmentBaselineKind {"], interfaces="licensing/interfaces/other.txt")
        self.commit()
        self.assertIn(f"interfaces must be {self.LIST}", self.check("--base", base)[1])

    def test_a_file_that_left_the_baseline_may_change_without_taking_more_of_its_origin(self):
        base = self.interface_file()
        self.rewrite()
        self.keep_with_list(line.strip() for line in self.DECLARATIONS if line != "}")
        self.leave_baseline()
        left = self.commit()
        self.assertEqual(self.check("--base", base)[0], 0)
        self.rewrite(extra=["    let one_more_specification_step = value * 99;"])
        edited = self.commit()
        code, output = self.check("--base", left)
        self.assertEqual(code, 0, output)
        self.rewrite(kept_body=15)
        self.commit()
        self.assertIn(f"{self.PATH}: 38% of the substantive lines this class R file had when it entered the "
                      f"baseline are in changed files", self.check("--base", edited)[1])

    def test_declaration_lines_of_rust_files(self):
        sample = """\
//! Module text.
use std::fmt;
#[derive(
    Clone, Copy, Debug,
)]
#[repr(u8)]
pub enum Kind {
    /// A variant.
    First = 0,
    Second(TypeName,
        OtherTypeName),
    Third { inner: u32 },
}
pub struct Record {
    pub ascent: f32,
    descent: f32,
    pub(crate) leading:
        f32,
}
pub const LIMIT: usize = 512;
pub const NORMAL: Self = Self {
    ordinal: false,
};
#[cfg_attr(
    feature = "constructor-tokens",
    derive(Tokens)
)]
#[cfg(feature = "a-feature-with-a-long-name")]
const TABLE: [u8; 4] = [1, 2, 3, 4];
static LIST: &[u32] = &[
    100, 200,
];
impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        First,
    }
}
pub fn compute(
    value: u32,
) -> Kind where TypeName: Clone {
    let brace = '{';
    let text = "a { brace";
}
fn one_line() -> u32 { 42 }
fn empty() {}
#[doc = "written as an attribute"]
#[custom_macro(let x = 2; x)]
#[must_use]
pub fn commented(value: u32) -> u32 /* a comment with more text */ {
}
pub fn short(value: u32) -> u32 { // ok
}
macro_rules! some_macro { () => { compute(1) } }
pub trait Provider {
    fn provide(&self) -> Kind;
}
"""
        flags = "".join("D" if flag else "." for flag in rust_items.declaration_flags(sample))
        features = frozenset({"constructor-tokens"})
        self.assertTrue(rust_items.interface_only('feature = "constructor-tokens",', features))
        self.assertFalse(rust_items.interface_only('feature = "constructor-tokens",'))
        self.assertFalse(rust_items.interface_only('feature = "other-feature",', features))
        self.assertFalse(rust_items.interface_only('name = "constructor-tokens",', features))
        self.assertTrue(rust_items.interface_only("pub fn provide<'a>(&'a self) -> Option<&'a Kind>;"))
        self.assertFalse(rust_items.interface_only("pub const THIN: Self = Self(100.0);"))
        write(self.root, {"crates/plain/Cargo.toml": '[package]\n[features]\nconstructor-tokens = []\n'})
        self.commit()
        self.assertEqual(check_provenance.crate_features(self.root, "crates/plain/src/lib.rs"), features)
        self.assertEqual(flags, "..DDDDD.DDDDDDD.DD.DD..DDDDD.D..DD...DDD....D..D..D..DD.")

    def test_exceptions_name_exactly_the_eleven_files(self):
        self.assertEqual(len(check_provenance.EXCEPTIONS), 11)
        for path in check_provenance.EXCEPTIONS:
            self.assertTrue((common.ROOT / path).is_file(), path)

    def exception(self, path, shares, **fields):
        row = {"approved_by": "the project owner", "reason": "written independently; names other code uses",
               "sha256": hashlib.sha256((self.root / path).read_bytes()).hexdigest(), **shares}
        if path.endswith(".rs"):
            row.update(interfaces=f"licensing/interfaces/{path}.txt",
                       name_sources="20 variant names from the specification, 3 from Div's own API")
        row.update(fields)
        self.approve(path, "exception", **{key: value for key, value in row.items() if value is not None})

    RS_SHARES = {"kept": "38.0", "kept_in_order": "38.0", "listed": "23.0", "rest": "15.0", "rest_in_order": "15.0"}

    def test_a_recorded_exception_admits_a_named_file_over_the_limit(self):
        base = self.interface_file()
        self.rewrite(kept_body=15)
        write(self.root, {self.LIST: "".join(line.strip() + "\n" for line in self.DECLARATIONS if line != "}")})
        self.leave_baseline()
        with mock.patch.object(check_provenance, "EXCEPTIONS", frozenset({self.PATH})):
            self.exception(self.PATH, self.RS_SHARES)
            entered = self.commit()
            code, output = self.check("--base", base)
            self.assertEqual(code, 0, output)
            self.assertIn(f"{self.PATH}: keeps 38% of its substantive lines in any order (38% in order); 23% are on "
                          f"its interface list; the rest is 15% in any order (15% in order) (recorded exception)",
                          output)
            # After the entry an ordinary edit needs no row while the file holds
            # no more of its origin ...
            self.rewrite(kept_body=15, extra=["    let one_more_specification_step = value * 99;"])
            edited = self.commit()
            code, output = self.check("--base", entered)
            self.assertEqual(code, 0, output)
            # ... and more of it is refused, also with a second exception row.
            self.rewrite(kept_body=20)
            self.exception(self.PATH, {"kept": "43.0", "kept_in_order": "43.0", "listed": "23.0", "rest": "20.0",
                                       "rest_in_order": "20.0"})
            self.commit()
            output = self.check("--base", edited)[1]
            self.assertIn(f"{self.PATH}: 43% of the substantive lines this class R file had", output)
            self.assertIn(f"{self.PATH}: a keep or exception row for the file is already recorded at the base; "
                          f"a file is admitted once", output)
            self.assertNotIn("(recorded exception)", output)

    def test_one_change_adds_one_exception_row_per_file(self):
        base = self.interface_file()
        self.rewrite(kept_body=15)
        write(self.root, {self.LIST: "".join(line.strip() + "\n" for line in self.DECLARATIONS if line != "}")})
        with mock.patch.object(check_provenance, "EXCEPTIONS", frozenset({self.PATH})):
            self.exception(self.PATH, self.RS_SHARES)
            self.exception(self.PATH, self.RS_SHARES, reason="a second row")
            self.commit()
            code, output = self.check("--base", base)
        self.assertEqual(code, 1)
        self.assertIn(f"{self.PATH}: this change adds 2 keep or exception rows for the file; it gets one", output)
        self.assertIn("class R files change only by", output)

    def test_a_row_admits_only_a_class_r_entry_of_the_base(self):
        self.interface_file()
        self.leave_baseline()
        left = self.commit()
        self.rewrite(kept_body=15)
        write(self.root, {self.LIST: "".join(line.strip() + "\n" for line in self.DECLARATIONS if line != "}")})
        with mock.patch.object(check_provenance, "EXCEPTIONS", frozenset({self.PATH})):
            self.exception(self.PATH, self.RS_SHARES)
            self.commit()
            output = self.check("--base", left)[1]
        self.assertIn(f"{self.PATH}: a keep or exception row admits a class R entry of the base's baseline", output)

    def test_a_recorded_exception_is_refused_without_every_field(self):
        base = self.interface_file()
        self.rewrite(kept_body=15)
        write(self.root, {self.LIST: "".join(line.strip() + "\n" for line in self.DECLARATIONS if line != "}")})
        cases = [
            ({"rest": "14.0"}, f"{self.PATH}: the exception row states rest = 14.0, the measured value is 15.0%"),
            ({"kept_in_order": "30"}, "states kept_in_order = 30, the measured value is 38.0%"),
            ({"kept": "39.0"}, f"{self.PATH}: the exception row states kept = 39.0, the measured value is 38.0%; "
                               f"state it exactly, to one decimal"),
            ({"listed": "23.04"}, None),
            ({"sha256": "0" * 64}, "the exception row's sha256 is not that of the file's content"),
            ({"sha256": None}, "an exception row gives sha256"),
            ({"name_sources": "from the specification"}, "gives name_sources, where the names beyond the interface"),
            ({"reason": None}, "an exception row gives its reason"),
            ({"listed": None}, "an exception row gives listed, the measured share"),
            ({"interfaces": None}, "an exception row for a Rust file names its interface list"),
            ({"approved_by": "the lead"}, 'an exception is approved_by = "the project owner"'),
        ]
        with mock.patch.object(check_provenance, "EXCEPTIONS", frozenset({self.PATH})):
            for fields, message in cases:
                with self.subTest(message=message, fields=fields):
                    approvals = self.root / check_provenance.APPROVALS
                    if approvals.exists():
                        approvals.unlink()
                    self.exception(self.PATH, self.RS_SHARES, **fields)
                    self.commit()
                    code, output = self.check("--base", base)
                    if message is None:  # the same value at one decimal
                        self.assertEqual(code, 0, output)
                        continue
                    self.assertEqual(code, 1)
                    self.assertIn(message, output)
                    self.assertIn("class R files change only by", output)
        # A file not named in EXCEPTIONS needs a rule change first.
        (self.root / check_provenance.APPROVALS).unlink()
        self.exception(self.PATH, self.RS_SHARES)
        self.commit()
        output = self.check("--base", base)[1]
        self.assertIn(f"{self.PATH} is not one of the files in check_provenance.EXCEPTIONS", output)
        self.assertIn("class R files change only by", output)

    def test_a_recorded_exception_for_a_file_without_a_list(self):
        path = "crates/plain/data.csv"
        rows = [f"property_number_{i},keyword_value,{i}" for i in range(100)]
        write(self.root, {path: "\n".join(rows) + "\n"})
        self.commit()
        base = self.seed(f"R {path}")
        kept = rows[::-1][:30]  # 30% kept, out of order
        write(self.root, {path: "\n".join([f"generated_row_{i},own_value" for i in range(50)] + kept) + "\n"})
        self.commit()
        csv = {"kept": "30.0", "kept_in_order": "1.0", "listed": "0", "rest": "30.0", "rest_in_order": "1.0"}
        with mock.patch.object(check_provenance, "EXCEPTIONS", frozenset({path})):
            self.exception(path, {**csv, "listed": "5"})
            self.commit()
            self.assertIn("a file without an interface list states listed = 0, rest = kept and rest_in_order = "
                          "kept_in_order", self.check("--base", base)[1])
            (self.root / check_provenance.APPROVALS).unlink()
            self.exception(path, csv)
            self.commit()
            code, output = self.check("--base", base)
            self.assertEqual(code, 0, output)
            self.assertIn(f"{path}: keeps 30% of its substantive lines in any order (1% in order); 0% are on its "
                          f"interface list; the rest is 30% in any order (1% in order) (recorded exception)", output)

    def test_downgrading_a_class_r_entry_needs_a_structured_approval(self):
        base = self.class_r_file()
        self.seed("P crates/plain/src/lib.rs", approval="downgraded, approved in the test")
        self.assertIn("crates/plain/src/lib.rs: a change from class R to P needs a structured approval",
                      self.check("--base", base)[1])
        self.approve("crates/plain/src/lib.rs", "downgrade")
        self.commit()
        code, output = self.check("--base", base)
        self.assertEqual(code, 0, output)

    def test_root_option_checks_another_checkout(self):
        base = self.class_r_file()
        write(self.root, {"crates/plain/src/lib.rs": self.LINES.replace("(3)", "(4)")})
        self.commit()
        code, output = run(check_provenance.main, "--root", str(self.root), "--base", base,
                           root=Path(tempfile.gettempdir()) / "not-a-checkout")
        self.assertEqual(code, 1)
        self.assertIn("class R files change only by", output)

    def test_ci_runs_the_base_branch_copy_of_the_rules(self):
        workflow = (common.ROOT / ".github" / "workflows" / "ci.yml").read_text(encoding="utf-8")
        step = workflow.split("- name: Check licensing provenance and pull request sources\n", 1)[1]
        step = step.split("\n      - name:", 1)[0]
        self.assertIn('git archive "$BASE_SHA" tools/licensing | tar -x -C "$base_tools"', step)
        self.assertIn('python3 -I "$base_tools/tools/licensing/check_provenance.py" --root "$GITHUB_WORKSPACE" '
                      '--base "$BASE_SHA"', step)
        self.assertNotIn("python3 tools/licensing/check_provenance.py --base", step)


class DependencyLicenceTests(unittest.TestCase):
    def setUp(self):
        self.root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.root, ignore_errors=True)
        lock = {"lockfileVersion": 3, "packages": {
            "": {"name": "site"},
            "node_modules/ok": {"version": "1.0.0", "license": "MIT"},
            "node_modules/dual": {"version": "2.0.0", "license": "(MIT OR " + "GPL" + "-3.0)"},
            "node_modules/bad": {"version": "3.0.0", "license": "LGPL" + "-3.0-or-later"},
            "node_modules/none": {"version": "4.0.0"},
        }}
        import json
        write(self.root, {
            "site/package-lock.json": json.dumps(lock),
            "vendor/x/Cargo.lock": "",
            ".github/workflows/ci.yml": "jobs:\n  a:\n    steps:\n      - run: |\n"
                                        "          python -m pip install Pillow==12.2.0 \\\n"
                                        "            tool>=1.0\n"
                                        "          npm ci --no-audit\n"
                                        "          cargo install cargo-fuzz --locked\n",
        })
        git(self.root, "init", "-q")
        git(self.root, "add", "-A")
        for name, value in (("CARGO_MANIFESTS", ()), ("CARGO_SUBSET_LOCKS", ()),
                            ("NPM_LOCKS", ("site/package-lock.json",))):
            original = getattr(check_dependency_licences, name)
            setattr(check_dependency_licences, name, value)
            self.addCleanup(setattr, check_dependency_licences, name, original)

    def data(self, extra=""):
        write(self.root, {"licensing/dependencies.toml": "schema = 1\n" + extra})
        return check_dependency_licences.check(self.root)

    def test_findings(self):
        errors, counts, used = self.data()
        text = "\n".join(errors)
        self.assertEqual(counts["npm"], 4)
        self.assertNotIn("npm ok ", text)
        self.assertNotIn("npm dual ", text)
        self.assertIn("npm bad 3.0.0 (site/package-lock.json)", text)
        self.assertIn("npm none 4.0.0 (site/package-lock.json): no licence declared", text)
        self.assertIn("ci.yml:5: pip Pillow 12.2.0 is not a reviewed [[tool]]", text)
        self.assertIn("ci.yml:5: pip install of tool has no pinned version", text)
        self.assertIn("cargo install of cargo-fuzz has no pinned version", text)
        self.assertIn("vendor/x/Cargo.lock: a lockfile this check neither reads", text)
        self.assertEqual(used, [])

    def test_exceptions_are_exact(self):
        bad = "LGPL" + "-3.0-or-later"
        errors, _, used = self.data(
            f'[[exception]]\necosystem = "npm"\nname = "bad"\nversion = "3.0.0"\nlicence = "{bad}"\n'
            'kind = "build-tool"\nreason = "test"\nstatus = "pending_user_decision"\n'
            '[[exception]]\necosystem = "npm"\nname = "none"\nversion = "4.0.1"\nlicence = "NONE"\n'
            'kind = "data"\nreason = "test"\nstatus = "approved"\n'
            '[[tool]]\necosystem = "pip"\nname = "Pillow"\nversion = "12.2.0"\nspdx = "MIT"\nevidence = "test"\n'
            '[[ignored_lockfile]]\npath = "vendor/x/Cargo.lock"\nreason = "test"\n')
        self.assertEqual(used, [f"npm bad 3.0.0 {bad} (build-tool, pending_user_decision)"])
        text = "\n".join(errors)
        self.assertNotIn("npm bad", text)
        self.assertNotIn("Pillow", text)
        self.assertNotIn("vendor/x", text)
        self.assertIn("npm none 4.0.0", text)
        self.assertIn("exception npm none 4.0.1 matches no dependency", text)

    def test_names_of_the_gpl_family(self):
        matches = check_dependency_licences.GPL_FAMILY.search
        for name in ("LGPL-2.1-or-later.txt", "GPL-3.0.txt", "LICENSE-GPL", "LICENSE.AGPLv3", "LicenseLGPL.md",
                     "gpl.txt", "gplv2", "lgpl-3.0", "GPLv2.TXT", "COPYING.LIB", "COPYING.LESSER", "COPYING3",
                     "COPYING3.LIB", "LICENSE.GNU", "license-lesser.txt"):
            self.assertTrue(matches(name), name)
        for name in ("LICENSE", "COPYING", "COPYING.txt", "LICENSE-MIT", "stringplus.rs", "imgplane.c", "libgplx.so",
                     "license_signup.rs", "simplelib.rs", "gnu.rs", "lesser.rs", "COPYING2020.md"):
            self.assertFalse(matches(name), name)

    def test_files_of_the_gpl_family_need_a_row(self):
        home = self.root / "cargo-home"
        original = os.environ.get("CARGO_HOME")
        os.environ["CARGO_HOME"] = str(home)
        self.addCleanup(lambda: os.environ.pop("CARGO_HOME") if original is None
                        else os.environ.__setitem__("CARGO_HOME", original))
        source = '"registry+https://github.com/rust-lang/crates.io-index"'
        write(self.root, {
            "vendor/x/Cargo.lock": "".join(
                f'[[package]]\nname = "{name}"\nversion = "{version}"\nsource = {source}\n\n'
                for name, version in (("protocols", "0.3.12"), ("clean", "1.0.0"), ("absent", "2.0.0"))),
            "cargo-home/registry/src/index/protocols-0.3.12/LICENSE.txt": "MIT",
            "cargo-home/registry/src/index/protocols-0.3.12/data/LICENSES/LGPL-2.1-or-later.txt": "",
            "cargo-home/registry/src/index/clean-1.0.0/LICENSE.txt": "MIT",
            "cargo-home/registry/src/index/unlocked-1.0.0/COPYING.LIB": "",
            "site/node_modules/ok/gpl/notice.txt": "",
        })

        def found(extra=""):
            errors, counts, used = self.data(extra)
            return ([e for e in errors if "GPL family" in e or "licence file row" in e], counts, used)

        def row(ecosystem, name, version, path, status="approved", more=""):
            return (f'[[licence_file]]\necosystem = "{ecosystem}"\nname = "{name}"\nversion = "{version}"\n'
                    f'path = "{path}"\nreason = "test"\nstatus = "{status}"\n{more}')

        errors, counts, _ = found()
        self.assertEqual(len(errors), 2, errors)
        self.assertIn("cargo protocols 0.3.12 (vendor/x/Cargo.lock): holds data/LICENSES/LGPL-2.1-or-later.txt",
                      errors[0] + errors[1])
        self.assertIn("npm ok 1.0.0 (site/package-lock.json): holds gpl/notice.txt", errors[0] + errors[1])
        self.assertEqual(counts["packages searched for file names of the GPL family"], 3)
        self.assertEqual(counts["locked packages not on this disk"], 4)

        rows = (row("cargo", "protocols", "0.3.12", "data/LICENSES/LGPL-2.1-or-later.txt", "pending_user_decision")
                + row("npm", "ok", "1.0.0", "gpl/notice.txt"))
        errors, _, used = found(rows)
        self.assertEqual(errors, [])
        self.assertEqual(used, ["cargo protocols 0.3.12 data/LICENSES/LGPL-2.1-or-later.txt "
                                "(licence file, pending_user_decision)",
                                "npm ok 1.0.0 gpl/notice.txt (licence file, approved)"])
        # Another version, a file that is gone and one only a build fetches.
        errors, _, _ = found(rows.replace("0.3.12", "0.3.13") + row("cargo", "clean", "1.0.0", "COPYING.LIB")
                             + row("cargo", "clean", "1.0.0", "fetched/GPLv2.TXT", more="fetched_by_build = true\n")
                             + row("cargo", "absent", "2.0.0", "COPYING.LIB"))
        text = "\n".join(errors)
        self.assertEqual(len(errors), 3, errors)
        self.assertIn("cargo protocols 0.3.12 (vendor/x/Cargo.lock): holds", text)
        self.assertIn("licence file row: cargo protocols 0.3.13 is no locked package", text)
        self.assertIn("licence file row: cargo clean 1.0.0 has no file COPYING.LIB", text)
        with self.assertRaises(ValueError):
            self.data(row("cargo", "clean", "1.0.0", "COPYING.LIB", "fine"))

    def test_a_bundled_licence_off_the_allowlist_needs_a_status(self):
        def record(licence, status=None):
            return (f'[[bundled]]\nname = "Lib (in Skia)"\nsource = "test"\nlicence = "{licence}"\nnote = "test"\n'
                    + (f'status = "{status}"\n' if status else ""))

        self.assertEqual(self.data(record("MIT (its manifest)"))[2], [])
        for status in ("pending_user_decision", "approved"):
            self.assertEqual(self.data(record("IJG AND Zlib (its README)", status))[2],
                             [f"Lib (in Skia): IJG AND Zlib (bundled, {status})"])
        for rows in (record("IJG AND Zlib (its README)"), record("FTL"), record("FTL", "fine"), record("MIT", "fine")):
            with self.assertRaisesRegex(ValueError, "bundled record Lib"):
                self.data(rows)

    def test_pinned_parsing(self):
        self.assertEqual(check_dependency_licences.pinned("npm", ["--prefix", "$P", "--no-save", "acorn@8.14.0"]),
                         [("acorn", "8.14.0")])
        self.assertEqual(check_dependency_licences.pinned("cargo", ["cargo-audit", "--version", "=0.22.2",
                                                                    "--root", "x"]),
                         [("cargo-audit", "0.22.2")])
        self.assertEqual(check_dependency_licences.pinned("cargo", ["cargo-fuzz", "--version", "0.12"]),
                         [("cargo-fuzz", None)])


class PrSourcesTests(unittest.TestCase):
    TEMPLATE = "## Summary\n\nx\n\n## Sources\n\n<!--\nRequired.\n- Ported: L0042\n-->\n"

    def test_section_rules(self):
        check = check_pr_sources.check
        self.assertIn("no '## Sources' section", check("## Summary\nx\n", set())[0])
        self.assertIn("is empty", check(self.TEMPLATE, set())[0])
        self.assertEqual(check(self.TEMPLATE + "Original work.\n", set()), [])
        self.assertEqual(check(self.TEMPLATE.replace("\n", "\r\n") + "Specification: CSS Box 4.\r\n", set()), [])
        self.assertIn("L0172", check(self.TEMPLATE + "Ported: L0042.\n", {"L0172", "L0042"})[0])
        self.assertEqual(check(self.TEMPLATE + "Ported: L0172, M0021.\n\n## Notes\n", {"L0172", "M0021"}), [])
        self.assertIn("F0002", check(self.TEMPLATE + "Facts: F0001.\n", {"F0002"})[0])
        self.assertEqual(check(self.TEMPLATE + "Facts: F0002.\n", {"F0002"}), [])
        self.assertIn("crates/a/src/b.rs", check(self.TEMPLATE + "Original work.\n", set(), {"crates/a/src/b.rs"})[0])
        self.assertEqual(check(self.TEMPLATE + "Baseline: crates/a/src/b.rs (class R), approved in #1.\n",
                               set(), {"crates/a/src/b.rs"}), [])

    def test_ledger_ids(self):
        self.assertEqual(check_pr_sources.ledger_ids(LEDGER), {"L0001", "L0002", "L0003", "M0001", "F0001"})

    def test_body_file_is_read_as_text(self):
        # A description is untrusted: shell syntax in it is text, never run or expanded.
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            git(root, "init", "-q")
            write(root, {"licensing/ledger.toml": ""})
            git(root, "add", "-A")
            git(root, "commit", "-q", "-m", "base")
            marker = (root / "marker").as_posix()
            body = self.TEMPLATE + f"Original work. $(touch {marker}) `touch {marker}` ${{GH_TOKEN}} $PR_NUMBER\n"
            (root / "body.md").write_text(body, encoding="utf-8", newline="\n")
            seen = []
            real = check_pr_sources.check
            with mock.patch.object(check_pr_sources, "check", lambda text, *rest: seen.append(text) or real(text, *rest)):
                code, output = run(check_pr_sources.main, "--base", "HEAD", "--body-file", str(root / "body.md"),
                                   root=root)
            self.assertEqual((code, seen), (0, [body]), output)
            self.assertFalse(Path(marker).exists())

    def test_ci_reads_the_live_description_into_a_file(self):
        workflow = (common.ROOT / ".github" / "workflows" / "ci.yml").read_text(encoding="utf-8")
        self.assertNotIn("github.event.pull_request.body", workflow)
        job = workflow.split("\n  python-accountability:\n", 1)[1].split("\n    steps:\n", 1)[0]
        self.assertIn("      pull-requests: read\n", job + "\n")
        fetch = [line.strip() for line in workflow.splitlines()
                 if line.strip().startswith('gh api "repos/$GITHUB_REPOSITORY/pulls/$PR_NUMBER"')]
        self.assertEqual(fetch, ['gh api "repos/$GITHUB_REPOSITORY/pulls/$PR_NUMBER" --jq \'.body // ""\' '
                                 '> "$RUNNER_TEMP/pr-body.md"'])
        self.assertIn('check_pr_sources.py --base "$BASE_SHA" --body-file "$RUNNER_TEMP/pr-body.md"', workflow)
        bash = shutil.which("bash")
        if os.name != "posix" or bash is None:
            self.skipTest("the workflow step runs in a POSIX shell")
        with tempfile.TemporaryDirectory() as tmp:
            tmp = Path(tmp)
            (tmp / "bin").mkdir()
            marker = tmp / "marker"
            body = f"## Sources\n\nOriginal work. $(touch {marker}) `touch {marker}` $GH_TOKEN ${{PR_NUMBER}}\n"
            (tmp / "body").write_text(body, encoding="utf-8", newline="\n")
            gh = tmp / "bin" / "gh"
            gh.write_text('#!/bin/sh\nprintf \'%s\\n\' "$*" > "$FAKE_ARGS"\ncat "$FAKE_BODY"\n'
                          'exit "${FAKE_STATUS:-0}"\n', encoding="utf-8", newline="\n")
            gh.chmod(0o755)
            env = {**os.environ, "PATH": f"{tmp / 'bin'}{os.pathsep}{os.environ.get('PATH', '')}",
                   "GITHUB_REPOSITORY": "owner/repo", "PR_NUMBER": "7", "RUNNER_TEMP": str(tmp),
                   "GH_TOKEN": "token", "FAKE_ARGS": str(tmp / "args"), "FAKE_BODY": str(tmp / "body")}
            # GitHub runs a step's script with `bash -e`.
            result = subprocess.run([bash, "-e", "-c", fetch[0]], cwd=tmp, env=env, capture_output=True)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual((tmp / "pr-body.md").read_text(encoding="utf-8"), body)
            self.assertEqual((tmp / "args").read_text(encoding="utf-8"),
                             'api repos/owner/repo/pulls/7 --jq .body // ""\n')
            self.assertFalse(marker.exists())
            failed = subprocess.run([bash, "-e", "-c", fetch[0] + "\necho after"], cwd=tmp,
                                    env={**env, "FAKE_STATUS": "1"}, capture_output=True)
            self.assertNotEqual(failed.returncode, 0)
            self.assertNotIn(b"after", failed.stdout)


if __name__ == "__main__":
    unittest.main()
