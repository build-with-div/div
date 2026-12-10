"""Tests of the licence guard's shared library, fetch tool and notice generator.

Every header here is made up. Copyleft phrases are assembled at run time so
that no file in the repository carries one. Nothing touches the network.
"""

from __future__ import annotations

import base64
import contextlib
import io
import os
import shutil
import stat
import tempfile
import textwrap
import unittest
from pathlib import Path

from tools.licensing import common, fetch_upstream, generate_notices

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
        path = url.split("/147.0.7727.50/", 1)[-1].split("/09d377d9438dc95267369f74a073acd81bdde38f/", 1)[-1]
        path = path.removesuffix("?format=TEXT")
        if path in self.status:
            raise fetch_upstream.Refused(self.status[path])
        data = self.files[path]
        return base64.b64encode(data.encode() if isinstance(data, str) else data)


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

    def test_validation_errors(self):
        cases = [
            ('spdx = "BSD-2-Clause"\nnotice = "own"', 'spdx = "MPL-2.0"\nnotice = "own"', "not on the allowlist"),
            ('id = "L0002"', 'id = "L0001"', "duplicate id"),
            ('revision = "147.0.7727.50"\nspdx = "BSD-2', 'revision = "146"\nspdx = "BSD-2', "not pinned"),
            ('notice = "chromium-147"\nlicence_evidence', 'notice = ""\nlicence_evidence', "needs a notice"),
            ('ported_to = ["crates/demo/src/b.rs"]', 'ported_to = ["crates/demo/src/missing.rs"]', "does not exist"),
            ('licence_evidence = "test"\nported_to = ["crates/demo/src/a.rs"]',
             'licence_evidence = ""\nported_to = ["crates/demo/src/a.rs"]', "licence_evidence is required"),
        ]
        for old, new, message in cases:
            with self.subTest(message=message):
                self.setUp()
                self.edit(old, new)
                with self.assertRaises(common.LedgerError) as caught:
                    self.load()
                self.assertIn(message, str(caught.exception))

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


class RepositoryTests(unittest.TestCase):
    def test_repository_ledger_is_valid_and_notices_are_current(self):
        ledger = common.load_ledger()
        self.assertTrue(ledger.sources)
        with contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(generate_notices.main(["--check"]), 0)

    def test_guard_sources_carry_no_copyleft_phrase(self):
        for path in Path(common.ROOT, "tools", "licensing").glob("*.py"):
            self.assertIsNone(common.copyleft_marker(path.read_text(encoding="utf-8")), path.name)


if __name__ == "__main__":
    unittest.main()
