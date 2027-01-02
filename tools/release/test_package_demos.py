"""Tests of tools/release/package_demos.py and demo_notices.py.

    python -m unittest tools.release.test_package_demos

They build no program: small files with the headers of one stand in.
"""

from __future__ import annotations

import argparse
import contextlib
import dataclasses
import io
import os
import re
import struct
import tempfile
import tomllib
import unittest
from pathlib import Path
from unittest import mock

from tools.release import demo_notices, package_demos, source_notices
from tools.release.demo_notices import ROOT, CommentDecision, Component, Decision, NoticeError, OpenRow
from tools.release.package_demos import PackageError

MIT = "Permission is hereby granted, free of\ncharge, to any person"
APACHE = "   Apache License\n   Version 2.0, January 2004\n"
COMMIT = "0123456789" * 4


def windows_program(*libraries: str, late: tuple[str, ...] = (), console: bool = False, inside: bytes = b"") -> bytes:
    """A 64-bit Windows program that imports `libraries` and does nothing."""
    base, data = 0x200, bytearray(0x1000)
    texts = 0x400

    def table(at: int, step: int, name_at: int, names: tuple[str, ...]) -> None:
        nonlocal texts
        for index, name in enumerate(names):
            struct.pack_into("<I", data, at + step * index + name_at, 0x1000 + texts)
            data[texts:texts + len(name) + 1] = name.encode() + b"\0"
            texts += len(name) + 1

    table(0, 20, 12, libraries)
    table(0x200, 32, 4, late)
    header = bytearray(base)
    header[:2], header[0x40:0x44] = b"MZ", b"PE\0\0"
    struct.pack_into("<I", header, 0x3C, 0x40)
    struct.pack_into("<HH", header, 0x44, 0x8664, 1)
    struct.pack_into("<H", header, 0x40 + 20, 240)
    start = 0x40 + 24
    struct.pack_into("<H", header, start, 0x20B)
    struct.pack_into("<H", header, start + 68, 3 if console else 2)
    struct.pack_into("<I", header, start + 112 + 8, 0x1000)
    if late:
        struct.pack_into("<I", header, start + 112 + 13 * 8, 0x1200)
    struct.pack_into("<IIII", header, start + 240 + 8, len(data), 0x1000, len(data), base)
    return bytes(header) + bytes(data) + inside


def linux_program(*libraries: str, inside: bytes = b"") -> bytes:
    return b"\x7fELF\x02\x01\x01" + bytes(11) + struct.pack("<H", 62) + b"\0".join(map(str.encode, libraries)) + b"\0GLIBC_2.9\0GLIBC_2.39\0" + inside


class Texts(unittest.TestCase):
    def test_licence_files_are_told_from_code(self) -> None:
        for name in ("LICENSE", "LICENSE-MIT", "licence.md", "COPYING", "UNLICENSE", "OFL.txt", "LICENSE-APACHE-2.0",
                     "LICENSE.Apache"):
            self.assertTrue(demo_notices.is_licence(name), name)
        for name in ("license.rs", "licensed.txt", "NOTICE", "README.md", "COPYING.LIB"):
            self.assertFalse(demo_notices.is_licence(name), name)
        for name in ("NOTICE", "THIRD_PARTY.md", "COPYRIGHT", "PATENTS"):
            self.assertTrue(demo_notices.is_notice(name), name)

    def test_every_part_of_a_licence_needs_a_text(self) -> None:
        self.assertTrue(demo_notices.covers("MIT OR Apache-2.0", [MIT]))
        self.assertTrue(demo_notices.covers("MIT/Apache-2.0", [APACHE]))
        self.assertTrue(demo_notices.covers("Apache-2.0 AND MIT", [APACHE, MIT]))
        self.assertFalse(demo_notices.covers("Apache-2.0 AND MIT", [APACHE]))
        self.assertFalse(demo_notices.covers("(MIT OR Apache-2.0) AND Unicode-3.0", [MIT]))
        # Naming a licence is not its text, and an unknown one is not assumed.
        self.assertFalse(demo_notices.covers("Apache-2.0", ["Licensed under the Apache License, Version 2.0"]))
        self.assertFalse(demo_notices.covers("Made-Up-1.0", [MIT, APACHE]))

    def test_comment_marks_do_not_hide_a_text(self) -> None:
        self.assertTrue(demo_notices.covers("MIT", ["// Permission is hereby granted, free\n// of charge, to"]))

    def test_a_package_without_a_text_is_a_problem(self) -> None:
        entry = Component("lost", "1.0.0", "MIT", texts=[("COPYRIGHT", "Copyright Somebody")])
        self.assertEqual(demo_notices.settle(entry, {}, ROOT),
                         ["lost 1.0.0: no licence text for MIT, and no entry in package-texts.toml"])
        self.assertIn("declares no licence", demo_notices.settle(Component("bare", "1.0.0"), {}, ROOT)[0])

    def decision(self, status: str, licence: str = "Apache-2.0") -> dict:
        return {("lost", "1.0.0"): Decision("lost", "1.0.0", licence, ["LICENSE"], status, "Said why.")}

    def test_a_decision_adds_the_text_and_counts_only_when_approved(self) -> None:
        entry = Component("lost", "1.0.0", "Apache-2.0")
        self.assertEqual(demo_notices.settle(entry, self.decision("approved"), ROOT), [])
        self.assertIn("Apache License", entry.texts[0][1])
        self.assertEqual(entry.remark, "Said why.")
        entry = Component("lost", "1.0.0", "Apache-2.0")
        self.assertIn("wait for a decision", demo_notices.settle(entry, self.decision("pending_user_decision"), ROOT)[0])

    def test_an_approved_entry_must_still_bring_the_licence(self) -> None:
        def settled(licence: str, files: list[str], texts: list[tuple[str, str]]) -> list[str]:
            entry = Component("lost", "1.0.0", licence, texts=texts)
            decision = Decision("lost", "1.0.0", licence, files, "approved", "Said why.")
            return demo_notices.settle(entry, {("lost", "1.0.0"): decision}, ROOT)

        self.assertIn("no licence text for MIT", settled("MIT", [], [])[0])
        self.assertIn("no licence text for MIT", settled("MIT", ["LICENSE"], [])[0])
        self.assertIn("no licence text for MIT", settled("MIT", [], [("LICENSE", APACHE)])[0])
        self.assertIn("no licence text for MIT AND Apache-2.0", settled("MIT AND Apache-2.0", ["LICENSE"], [])[0])
        self.assertEqual(settled("MIT AND Apache-2.0", ["LICENSE"], [("LICENSE", MIT)]), [])

    def test_a_decision_does_not_hold_for_another_licence_or_version(self) -> None:
        for entry in (Component("lost", "1.0.0", "MIT"), Component("lost", "1.0.1", "Apache-2.0")):
            self.assertIn("no licence text", demo_notices.settle(entry, self.decision("approved"), ROOT)[0])

    def test_software_inside_a_package_gets_its_own_entry(self) -> None:
        def inside(files: list[str], status: str, linked: str = "holder") -> tuple:
            entry = Decision("part", "2", "Apache-2.0", files, status, "Said why.", "holder")
            return demo_notices.contained([Component(linked, "1")], {("part", "2"): entry}, ROOT)

        found, problems = inside(["LICENSE"], "approved")
        self.assertEqual([entry.title for entry in found], ["part 2"])
        self.assertEqual(problems, [])
        self.assertIn("waits for a decision", inside(["LICENSE"], "pending_user_decision")[1][0])
        self.assertIn("text is missing", inside([], "approved")[1][0])
        self.assertEqual(inside([], "approved", linked="another"), ([], []))

    def test_a_copyleft_file_is_named_and_not_reproduced(self) -> None:
        name = "LICENSES/" + "L" + "GPL-2.1-or-later.txt"
        entry = Component("mixed", "1.0.0", "MIT", texts=[("LICENSE", MIT), (name, "")])
        problems = demo_notices.settle(entry, {}, ROOT)
        self.assertEqual(len(problems), 1)
        self.assertIn(name, problems[0])
        self.assertEqual([text[0] for text in entry.texts], ["LICENSE"])

    def test_a_decision_does_not_hide_a_copyleft_file(self) -> None:
        name = "LICENSES/" + "L" + "GPL-2.1-or-later.txt"
        granted = "This library is free software; you can redistribute it under the terms of the GNU " + "General Public License."

        def settled(files: list[str], status: str = "approved") -> tuple[list[str], str, list[str]]:
            entry = Component("mixed", "1.0.0", "MIT", texts=[("LICENSE", MIT), (name, ""), ("COPYING", granted)],
                              copyleft_sources=["a.xml"])
            decision = Decision("mixed", "1.0.0", "MIT", [], status, "Said why.", copyleft=files)
            problems = demo_notices.settle(entry, {("mixed", "1.0.0"): decision}, ROOT)
            return problems, demo_notices.render("x", [entry]), [text[0] for text in entry.texts]

        problems, text, _ = settled([])
        for file in (name, "COPYING", "a.xml"):
            self.assertEqual(len([problem for problem in problems if f"its file {file} " in problem]), 1, problems)
            self.assertIn(f"Its file {file} ", text)
        self.assertEqual(len(settled([name])[0]), 2)
        # The entry names all three: no problem, but the notices still do.
        problems, text, packed = settled([name, "COPYING", "a.xml"])
        self.assertEqual(problems, [])
        self.assertIn(f"Its file {name} is named after a copyleft licence; it is not reproduced", text)
        self.assertIn("Its file a.xml places itself, or a part of it, under a copyleft licence; its comments are not "
                      "reproduced", text)
        self.assertEqual(packed, ["LICENSE", "COPYING"])
        self.assertEqual(len(settled([name, "COPYING", "a.xml"], "pending_user_decision")[0]), 4)
        self.assertIn("does not have: b.xml", settled([name, "COPYING", "a.xml", "b.xml"])[0][0])

    def test_vendored_texts_are_found_and_tests_are_not(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            for name in ("LICENSE", "vendored/COPYING", "LICENSES/Zlib.txt", "tests/LICENSE", "other/Cargo.toml",
                         "other/LICENSE", "src/license.rs"):
                (root / name).parent.mkdir(parents=True, exist_ok=True)
                (root / name).write_text("x")
            found = [path.relative_to(root).as_posix() for path in demo_notices.notice_files(root)]
            self.assertEqual(found, ["LICENSE", "LICENSES/Zlib.txt", "vendored/COPYING"])

    def test_the_tree_of_cargo_is_read(self) -> None:
        text = "itoa v1.0.18\nsyn v2.0.117 (proc-macro)\ntodo v0.2.0 (C:\\x y)\nitoa v1.0.18 (*)\n\n"
        self.assertEqual(demo_notices.parse_tree(text), {("itoa", "1.0.18"), ("syn", "2.0.117"), ("todo", "0.2.0")})
        with self.assertRaises(NoticeError):
            demo_notices.parse_tree("something else")

    def test_a_shared_text_is_written_once(self) -> None:
        text = demo_notices.render("x", [Component("a", "1", "MIT", texts=[("LICENSE", MIT)]),
                                         Component("b", "2", "MIT", texts=[("LICENSE", MIT + "  \r\n")]),
                                         Component("c", "3", "MIT")])
        self.assertEqual(text.count("Permission is hereby"), 1)
        self.assertIn("  a 1 (LICENSE)\n  b 2 (LICENSE)\n", text)
        self.assertEqual(text.count("MISSING HERE"), 1)


class SourceFiles(unittest.TestCase):
    """Copyright lines in the source files of a package."""

    def test_statements_are_told_from_mentions(self) -> None:
        for line, wanted in (
                ("/* Copyright 2014 Google Inc. All Rights Reserved.", "copyright 2014 google inc"),
                ("// Copyright (c) 2015-2020 The rust-hex Developers.", "copyright 2015-2020 the rust-hex developers"),
                ("// Copyright 2015 The X Developers. See the COPYRIGHT", "copyright 2015 the x developers"),
                ("Copyright \N{COPYRIGHT SIGN} 2008\N{EN DASH}2011 Kristian H", "copyright 2008-2011 kristian h"),
                ("Based on a test suite; (C) 2001-2006 Bart Massey, and Josh", "copyright 2001-2006 bart massey, and josh"),
                ("// Copyright Sebastian Wiesner <a@example.org>", "copyright sebastian wiesner"),
                ("copyright Alexander Huszagh.", "copyright alexander huszagh"),
                ("# SPDX-FileCopyrightText: 2015 Somebody", "copyright 2015 somebody"),
                ("Copyright: 2002 MIT", "copyright 2002 mit"),
                ("the text at \N{COPYRIGHT SIGN} WHATWG, CC BY 4.0", "copyright whatwg")):
            self.assertEqual(source_notices.statement_in(line), wanted, line)
        for line in ("See the COPYRIGHT file", "// http://rust-lang.org/COPYRIGHT.", "IN NO EVENT SHALL THE COPYRIGHT HOLDERS BE",
                     "The above copyright notice and this", "pub const XK_copyright: c_uint = 0x0a9;", "0 => Copyright,",
                     "pub CopyrightInfo: [u16; 128],", "pub const COPYRIGHT: Self = Self(61);", "(c) You must retain",
                     'let name = "Copyright 2022 The Font Authors";', "Copyright [yyyy] [name of copyright owner]"):
            self.assertIsNone(source_notices.statement_in(line), line)
        self.assertEqual(source_notices.statement_in("// Copyright (c)", "// 2018 Somebody"), "copyright 2018 somebody")

    def test_a_statement_is_found_in_another_spelling_of_it(self) -> None:
        texts = source_notices.normal("Copyright (c) 2014 The Rust\nProject Developers\n\n\N{COPYRIGHT SIGN} 2015 Google LLC")
        self.assertTrue(source_notices.holds(texts, "copyright 2014 the rust project developers"))
        self.assertTrue(source_notices.holds(texts, "copyright the rust project developers"))
        self.assertTrue(source_notices.holds(texts, "copyright 2015 google"))
        for other in ("copyright 2015 the rust project developers", "copyright 2015 goo", "copyright project developers"):
            self.assertFalse(source_notices.holds(texts, other), other)

    def test_the_whole_comment_is_taken(self) -> None:
        source = ("//! What this is for.\n\n// Copyright 2013 One\n//\n// Do as you like.\n\n// Without warranty.\n"
                  "use x; // Copyright 2014 Two\n/* A\n * Copyright 2015 Three\n */\nfn f() {}\n")
        found = source_notices.notices_in("a.rs", source)
        self.assertEqual([notice.statements for notice in found],
                         [("copyright 2013 one",), ("copyright 2014 two",), ("copyright 2015 three",)])
        self.assertEqual(found[0].text, "Copyright 2013 One\n\nDo as you like.\n\nWithout warranty.")
        self.assertEqual(found[2].text, "A\nCopyright 2015 Three")
        page = "<protocol>\n  <copyright>\n    Copyright 2010 One\n    Copyright 2011 Two\n\n    Do.\n  </copyright>\n  <x/>\n"
        found = source_notices.notices_in("a.xml", page)
        self.assertEqual([notice.statements for notice in found], [("copyright 2010 one", "copyright 2011 two")])
        self.assertTrue(found[0].text.startswith("Copyright 2010 One\nCopyright 2011 Two\n\nDo."), found[0].text)

    def package(self, files: dict[str, str], name: str = "ported") -> Component:
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        for file, text in files.items():
            path = Path(folder.name) / file
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text, encoding="utf-8")
        return demo_notices.component(
            {"name": name, "version": "1.0.0", "license": "MIT", "source": "registry+x", "repository": None,
             "homepage": None, "manifest_path": str(Path(folder.name) / "Cargo.toml")}, ROOT)

    PORTED = {"LICENSE": f"Copyright 2020 One\n{MIT}", "src/lib.rs": "// Copyright 2020 One\nmod table;\n",
              "src/table.rs": "/* Copyright 2014 Two Inc. All Rights Reserved.\n\n   Distributed under MIT license. */\n",
              "tests/a.rs": "// Copyright 2001 Three\n", "other/Cargo.toml": "", "other/a.rs": "// Copyright 2002 Four\n"}

    def test_a_line_that_no_text_has_is_a_problem(self) -> None:
        entry = self.package(self.PORTED)
        problems = demo_notices.settle(entry, {}, ROOT)
        self.assertEqual(problems, ["ported 1.0.0: copyright lines of its source files are in none of its texts: "
                                    "'copyright 2014 two inc' in src/table.rs"])
        # A decision about the licence text, approved or not, does not settle it.
        decision = Decision("ported", "1.0.0", "MIT", ["LICENSE"], "approved", "Said why.")
        problems = demo_notices.settle(self.package(self.PORTED), {("ported", "1.0.0"): decision}, ROOT)
        self.assertEqual(len(problems), 1)
        self.assertIn("'copyright 2014 two inc' in src/table.rs", problems[0])

    def test_an_entry_adds_the_comments(self) -> None:
        for status, wanted in (("approved", []), ("pending_user_decision",
                               ["ported 1.0.0: the notices in its source files wait for a decision (package-texts.toml)"])):
            entry = self.package(self.PORTED)
            comments = {"ported 1.0.0": CommentDecision(["ported 1.0.0"], status, "Said so.")}
            self.assertEqual(demo_notices.settle(entry, {}, ROOT, comments), wanted)
            text = demo_notices.render("x", [entry])
            self.assertIn("In src/table.rs:\n\nCopyright 2014 Two Inc. All Rights Reserved.\n\n", text)
            self.assertIn("Said so.", text)
        sound = {name: text for name, text in self.PORTED.items() if name != "src/table.rs"}
        self.assertIn("without need", demo_notices.settle(self.package(sound), {}, ROOT, comments)[0])
        # The comment of a file does not stand in for the package's licence text.
        bare = {"src/lib.rs": f"// Copyright 2020 One\n// {MIT.replace(chr(10), ' ')}\n"}
        problems = demo_notices.settle(self.package(bare), {}, ROOT, comments)
        self.assertIn("no licence text for MIT", problems[0])

    def test_a_source_file_under_a_copyleft_licence_is_named(self) -> None:
        secret = "<!-- SPDX-" + "License-Identifier: L" + "GPL-2.1-or-later\n     Copyright 2015 Five -->\n"
        entry = self.package(self.PORTED | {"src/table.rs": "", "p/five.xml": secret})
        problems = demo_notices.settle(entry, {}, ROOT)
        self.assertEqual(problems, ["ported 1.0.0: its file p/five.xml places itself, or a part of it, under a copyleft "
                                    "licence; its comments are not reproduced"])
        self.assertNotIn("2015 Five", demo_notices.render("x", [entry]))

    # A sentence of the LLVM exception to Apache-2.0, in the lines of a comment.
    EXCEPTION = ("if you combine or link compiled forms of this Software with\n// software that is licensed "
                 "under the\n// GPLv2")

    def test_a_copyleft_licence_is_found_without_a_word_about_copyright(self) -> None:
        # Put together here, so that no check takes this file for one of them.
        mozilla = "This Source Code " + "Form is subject to the terms of the Mozilla Public License, v. 2.0."
        lesser = "under the terms of the " + "GNU Lesser General Public License"
        code = "pub fn one() {}\n"
        under = {
            "mozilla.rs": f"// {mozilla} If a copy of the\n// licence was not distributed with this file, ask.\n{code}",
            "short.rs": "// Licensed " + f"under the LGPL-2.1.\n{code}",
            "wrapped.rs": "// Licensed\n// under the\n// " + f"GPL, version 2.\n{code}",
            "block.c": "/***\n * This is free software; you can   *\n * redistribute it and/or modify it *\n ***/\n",
            "hash.S": "# Released " + f"under\n# the {'EPL'} 2.0\n",
            "further-down.rs": code * 2000 + f"// This table may be used {lesser}.\n",
        }
        beside = {
            "mention.rs": f"// The GPL is a licence; so is the MPL. Neither is this file's.\n{code}",
            "exception.rs": f"// {self.EXCEPTION}.\n{code}",
        }
        entry = self.package(self.PORTED | {"src/table.rs": ""} | {f"src/{name}": text for name, text in (under | beside).items()})
        self.assertTrue(source_notices.under_copyleft(under["block.c"].replace("\n", "\r\n")))
        problems = demo_notices.settle(entry, {}, ROOT)
        self.assertEqual(len(problems), len(under), problems)
        for name in under:
            self.assertTrue(any(f"its file src/{name} places itself" in problem for problem in problems), name)
            self.assertIn(f"Its file src/{name} places itself", entry.remark)

    def test_the_llvm_exception_does_not_hide_another_licence(self) -> None:
        exception = self.EXCEPTION.replace("// ", "")
        granted = "The tests are distributed " + "under the terms of the GNU General Public License."
        for text, wanted in ((exception, []), (f"{exception}\n{granted}", ["LICENSE"])):
            entry = Component("x", "1", "MIT", texts=[("LICENSE", f"{MIT}\n{text}")])
            self.assertEqual([name for name, _ in demo_notices.copyleft_files(entry)], wanted)

    def test_no_source_is_opened_beside_a_copyleft_licence(self) -> None:
        with mock.patch.object(source_notices, "read_source", side_effect=AssertionError("opened")):
            entry = self.package(self.PORTED | {"LICENSES/" + "L" + "GPL-2.1-only.txt": "x"})
        problems = demo_notices.settle(entry, {}, ROOT)
        self.assertEqual(len(problems), 1)
        self.assertIn("the package's source files were not searched", problems[0])


class SkiaLibraries(unittest.TestCase):
    """The native libraries in Skia's build."""

    def setUp(self) -> None:
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)

    def libraries(self, *names: str) -> Path:
        for name in names:
            (self.folder / name).touch()
        return self.folder

    def test_each_library_brings_its_text(self) -> None:
        out = self.libraries("libskia.a", "libskshaper.a", "libpng.a", "libjpeg.a", "libjpeg12.a", "libskia-bindings.a")
        found = demo_notices.skia_components(out, ROOT)
        self.assertEqual([entry.name for entry in found], ["libjpeg-turbo", "libpng", "Skia"])
        self.assertTrue(all(body for entry in found for _, body in entry.texts))

    def test_an_unknown_library_stops_the_packaging(self) -> None:
        # Skia is built without ICU: a build that has it again stops here too.
        for name in ("mystery.lib", "icu.lib"):
            out = self.libraries("skia.lib", name)
            with self.assertRaisesRegex(NoticeError, name):
                demo_notices.skia_components(out, ROOT)
            (out / name).unlink()

    def test_a_folder_without_skia_stops_the_packaging(self) -> None:
        with self.assertRaisesRegex(NoticeError, "no Skia"):
            demo_notices.skia_components(self.libraries("png.lib"), ROOT)

    def test_before_a_build_every_library_is_looked_at(self) -> None:
        found = demo_notices.skia_components(None, ROOT)
        self.assertEqual({entry.name for entry in found}, {name for _, name, *_ in demo_notices.SKIA_LIBRARIES})
        self.assertTrue(all(body for entry in found for _, body in entry.texts))

    def test_the_command_texts_passes_before_a_build_when_all_is_approved(self) -> None:
        approved = {key: dataclasses.replace(entry, status="approved")
                    for key, entry in demo_notices.load_decisions().items()}
        output = io.StringIO()
        with mock.patch.object(demo_notices, "linked_packages", return_value=set()), \
                mock.patch.object(demo_notices, "package_components", return_value=[]), \
                mock.patch.object(demo_notices, "standard_library", return_value=(Component("Rust"), COMMIT)), \
                mock.patch.object(demo_notices, "load_decisions", return_value=approved), \
                mock.patch.object(demo_notices, "load_open_rows", return_value=[]), \
                contextlib.redirect_stdout(output):
            self.assertEqual(package_demos.main(["texts", "--system", "linux", "--offline"]), 0)

    def test_the_list_is_the_one_of_div_build(self) -> None:
        rust = (ROOT / "crates/div-cli/src/notices.rs").read_text(encoding="utf-8")
        table = rust[rust.index("const NATIVE:"):rust.index("/// Skia and the libraries built into it")]
        listed = {}
        for entry in table.split("NativeLibrary {")[1:]:
            libraries = re.findall(r'"([^"]+)"', re.search(r"libraries: &\[(.*?)\]", entry, re.S)[1])
            name, source = re.search(r'name: "([^"]+)"', entry)[1], re.search(r'source: "([^"]+)"', entry)[1]
            listed[name] = (tuple(libraries), source, tuple(re.findall(r'licences/skia/([^"]+)"', entry)))
        self.assertEqual({name: (libraries, source, copies)
                          for libraries, name, source, copies in demo_notices.SKIA_LIBRARIES}, listed)
        self.assertIn(f'COPIES_REVISION: &str = "{demo_notices.SKIA_REVISION}"', rust)


class Decisions(unittest.TestCase):
    def test_each_entry_belongs_to_the_locked_graph(self) -> None:
        lock = tomllib.loads((ROOT / "Cargo.lock").read_text(encoding="utf-8"))["package"]
        locked = {(package["name"], package["version"]) for package in lock}
        for key, decision in demo_notices.load_decisions().items():
            self.assertTrue(decision.note.endswith("."), key)
            if decision.part_of:
                self.assertIn(decision.part_of, {name for name, _ in locked})
            else:
                self.assertIn(key, locked)
            for file in decision.files:
                self.assertTrue((ROOT / file).is_file(), file)

        for title in demo_notices.load_comment_decisions():
            self.assertIn(tuple(title.split()), locked)

    def test_the_ports_of_googles_code_bring_its_licence(self) -> None:
        decisions, comments = demo_notices.load_decisions(), demo_notices.load_comment_decisions()
        for key in (("wuff", "0.2.9"), ("brotli-decompressor", "5.0.3")):
            texts = [demo_notices.read_text(ROOT / file) for file in decisions[key].files]
            self.assertTrue(demo_notices.covers("MIT", texts), key)
            self.assertIn("Google", decisions[key].note)
            self.assertIn(" ".join(key), comments)

    def test_origins_that_only_a_comment_names_have_an_entry(self) -> None:
        # The tool does not find such comments; these were found by hand.
        folder = ROOT / "vendor/skrifa-v0_40/src"
        texts = "\n".join(path.read_text(encoding="utf-8") for path in sorted(folder.rglob("*.rs")))
        freetype = r" o[fn] <https://gitlab\.freedesktop\.org/freetype/freetype/"
        self.assertEqual([len(re.findall(rf"{words}{freetype}", texts)) for words in ("[Bb]ased", "Direct port")],
                         [10, 1])
        decisions = demo_notices.load_decisions()
        entries = {name: decisions[name, version] for name, version in
                   (("skrifa", "0.40.0"), ("fastrand", "2.5.0"), ("libc", "0.2.184"), ("zvariant", "5.15.2"))}
        for name, origin in (("skrifa", "FreeType"), ("skrifa", "HarfBuzz"), ("fastrand", "Stack Overflow"),
                             ("libc", "Linux kernel"), ("zvariant", "GLib")):
            entry = Component(name, entries[name].version, entries[name].licence, texts=[("LICENSE", MIT)])
            problems = demo_notices.settle(entry, demo_notices.load_decisions(), ROOT)
            self.assertIn(origin, entry.remark)
            wanted = [] if entries[name].approved else [
                f"{entry.title}: its licence texts wait for a decision (package-texts.toml)"]
            self.assertEqual(problems, wanted)

    def test_an_unknown_status_is_refused(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "texts.toml"
            path.write_text('[[comments]]\npackages=["a 1"]\nstatus="fine"\nnote=""\n')
            with self.assertRaisesRegex(NoticeError, "unknown status"):
                demo_notices.load_comment_decisions(path)
            path.write_text('[[text]]\nname="a"\nversion="1"\nlicence="MIT"\nfiles=[]\nstatus="fine"\nnote=""\n')
            with self.assertRaisesRegex(NoticeError, "unknown status"):
                demo_notices.load_decisions(path)


class OpenRows(unittest.TestCase):
    """The rows of licensing/dependencies.toml that wait for a decision."""

    PENDING = 'status = "pending_user_decision"\n'
    PATTERNS = ('[[bundled]]\nname = "Patterns"\nsource = "a"\nlicence = "LicenseRef-a (said so)"\nnote = "a"\n' + PENDING)
    TOOL = ('[[exception]]\necosystem = "npm"\nname = "tool"\nversion = "1.0.0"\nlicence = "MPL-2.0"\n'
            'kind = "build-tool"\nreason = "a"\n' + PENDING)
    CRATE = TOOL.replace('"npm"', '"cargo"').replace('"tool"', '"crate"')
    FILE = ('[[licence_file]]\necosystem = "cargo"\nname = "crate"\nversion = "1.0.0"\npath = "docs/a.txt"\n'
            'reason = "a"\n' + PENDING)

    def setUp(self) -> None:
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)

    def rows(self, *rows: str) -> list[OpenRow]:
        path = self.folder / "dependencies.toml"
        path.write_text("schema = 1\n" + "\n".join(rows), encoding="utf-8")
        return demo_notices.load_open_rows(path)

    def sort(self, *rows: str, linked: tuple = (), skia: set[str] | None = None) -> tuple[list[str], list[str]]:
        return demo_notices.open_decisions(self.rows(*rows), set(linked), skia)

    def test_a_row_that_ships_is_a_problem(self) -> None:
        problems, others = self.sort(self.PATTERNS + "ships = true\n")
        self.assertEqual(problems, ["Patterns: its licence LicenseRef-a waits for a decision (dependencies.toml)"])
        self.assertEqual(others, [])

    def test_a_row_that_does_not_say_whether_it_ships_is_a_problem(self) -> None:
        # A misspelt field says nothing either.
        for row in (self.PATTERNS, self.TOOL, self.FILE, self.CRATE, self.TOOL + "ship = false\n"):
            problems, others = self.sort(row)
            self.assertEqual((len(problems), others), (1, []), row)
            self.assertIn("does not say whether it ships", problems[0])

    def test_a_build_tool_is_listed_and_is_no_problem(self) -> None:
        self.assertEqual(self.sort(self.TOOL + "ships = false\n"), ([], [
            "npm tool 1.0.0: its licence MPL-2.0 waits for a decision (dependencies.toml); "
            "its row says that it is not in the programs"]))

    def test_an_approved_row_is_not_open(self) -> None:
        self.assertEqual(self.rows((self.PATTERNS + self.TOOL).replace("pending_user_decision", "approved")), [])

    def test_a_linked_package_ships_whatever_its_row_says(self) -> None:
        row = self.CRATE + "ships = false\n"
        problems, others = self.sort(row, linked=[("crate", "1.0.0")])
        self.assertEqual(others, [])
        self.assertIn("says that it is not in the programs, but Cargo's graph links it", problems[0])
        for linked in ([("crate", "1.0.1")], [("another", "1.0.0")]):
            self.assertEqual(self.sort(row, linked=linked)[0], [])
        # A package of npm is not Cargo's package of that name.
        self.assertEqual(self.sort(self.TOOL + "ships = false\n", linked=[("tool", "1.0.0")])[0], [])

    def test_only_the_row_says_whether_a_file_or_a_bundled_thing_ships(self) -> None:
        # docs/CI.md says so: neither Cargo's graph nor Skia's build is asked.
        for row in (self.FILE, self.PATTERNS.replace('"Patterns"', '"crate"')):
            for skia in (None, {"Skia", "libpng"}):
                problems, others = self.sort(row + "ships = false\n", linked=[("crate", "1.0.0")], skia=skia)
                self.assertEqual((problems, len(others)), ([], 1), row)
                self.assertIn("its row says that it is not in the programs", others[0])
                problems, others = self.sort(row + "ships = true\n", skia=skia)
                self.assertEqual((len(problems), others), (1, []), row)

    def test_the_build_decides_also_about_a_linked_package(self) -> None:
        row = self.CRATE + 'ships = false\nskia_library = "libpng"\n'
        for skia, stops in ((None, True), ({"Skia", "libpng"}, True), ({"Skia"}, False)):
            self.assertEqual(bool(self.sort(row, linked=[("crate", "1.0.0")], skia=skia)[0]), stops, skia)

    def test_the_build_decides_about_a_library_in_skia(self) -> None:
        png, freetype = 'skia_library = "libpng"\n', 'ships = false\nskia_library = "FreeType"\n'
        # Before a build, the row decides.
        problems, others = self.sort(self.PATTERNS + png, self.FILE + freetype)
        self.assertEqual((len(problems), len(others)), (1, 1))
        self.assertIn("Patterns", problems[0])
        self.assertIn("crate 1.0.0, its file docs/a.txt: it waits for a decision", others[0])
        problems, others = self.sort(self.PATTERNS + png, self.FILE + freetype, skia={"Skia", "libpng"})
        self.assertIn("Skia's build has it", problems[0])
        self.assertIn("Skia's build has no FreeType", others[0])
        problems, others = self.sort(self.PATTERNS + png, self.FILE + freetype, skia={"Skia", "FreeType"})
        self.assertIn("says that it is not in the programs, but Skia's build has it", problems[0])
        self.assertIn("Skia's build has no libpng", others[0])

    def test_a_field_that_cannot_be_read_is_refused(self) -> None:
        for field, message in (('ships = "no"\n', "must be true or false"), ("ships = 0\n", "must be true or false"),
                               ('skia_library = "png"\n', "SKIA_LIBRARIES has no 'png'")):
            with self.assertRaisesRegex(NoticeError, message):
                self.rows(self.PATTERNS + field)
        with self.assertRaisesRegex(NoticeError, "unknown status"):
            self.rows(self.PATTERNS.replace("pending_user_decision", "fine"))
        with self.assertRaisesRegex(NoticeError, "cannot be used"):
            self.rows("[[")

    def collect(self, *built: str) -> demo_notices.Notices:
        """What the repository's own rows give, without the packages."""
        for name in built:
            (self.folder / name).touch()
        with mock.patch.object(demo_notices, "linked_packages", return_value=set()), \
                mock.patch.object(demo_notices, "package_components", return_value=[]), \
                mock.patch.object(demo_notices, "standard_library", return_value=(Component("Rust"), COMMIT)):
            return demo_notices.collect(ROOT, [], "windows", self.folder if built else None, True)

    def test_the_rows_of_the_repository(self) -> None:
        tables = tomllib.loads((ROOT / "licensing/dependencies.toml").read_text(encoding="utf-8"))
        rows = [row for kind in ("exception", "licence_file", "bundled") for row in tables[kind]
                if row.get("status") == "pending_user_decision"]
        for row in rows:
            self.assertIsInstance(row.get("ships"), bool, row["name"])
            if "(in Skia)" in row["name"]:
                self.assertTrue(row["name"].startswith(row["skia_library"]), row["name"])
        # What the demos hold on both systems, and FreeType, which they do not.
        before, after = self.collect(), self.collect("skia.lib", "libjpeg.lib", "libpng.lib")
        with_freetype = self.collect("freetype.lib")
        for name, stops in (("American English hyphenation patterns", True), ("libjpeg-turbo", True),
                            ("libpng", True), ("FreeType", False)):
            if not any(row["name"].startswith(name) for row in rows):
                continue
            for notices in (before, after):
                self.assertEqual(any(line.startswith(name) for line in notices.problems), stops, name)
                self.assertEqual(any(line.startswith(name) for line in notices.open_elsewhere), not stops, name)
            self.assertTrue(any(line.startswith(name) for line in with_freetype.problems), name)
        # None is left out.
        for notices in (before, after):
            listed = [line for line in notices.problems + notices.open_elsewhere if "(dependencies.toml)" in line]
            self.assertEqual(len(listed), len(rows))

    def test_the_command_texts_lists_both_kinds(self) -> None:
        rows = self.rows(self.PATTERNS, self.TOOL + "ships = false\n")
        approved = {key: dataclasses.replace(entry, status="approved")
                    for key, entry in demo_notices.load_decisions().items()}

        def run(rows: list[OpenRow]) -> tuple[int, str, str]:
            output, errors = io.StringIO(), io.StringIO()
            with mock.patch.object(demo_notices, "linked_packages", return_value=set()), \
                    mock.patch.object(demo_notices, "package_components", return_value=[]), \
                    mock.patch.object(demo_notices, "standard_library", return_value=(Component("Rust"), COMMIT)), \
                    mock.patch.object(demo_notices, "load_decisions", return_value=approved), \
                    mock.patch.object(demo_notices, "load_open_rows", return_value=rows), \
                    contextlib.redirect_stdout(output), contextlib.redirect_stderr(errors):
                code = package_demos.main(["texts", "--system", "windows", "--offline"])
            return code, output.getvalue(), errors.getvalue()

        code, output, errors = run(rows)
        self.assertEqual(code, 1)
        self.assertIn("package_demos: Patterns: its licence LicenseRef-a waits for a decision", errors)
        self.assertNotIn("tool", errors)
        self.assertIn("does not stop the packing: npm tool 1.0.0", output)
        code, output, errors = run(rows[1:])
        self.assertEqual((code, errors), (0, ""))
        self.assertIn("does not stop the packing: npm tool 1.0.0", output)


def mac_program(*libraries: str, weak: tuple[str, ...] = (), arch: int = 0x0100000C, inside: bytes = b"") -> bytes:
    """The header of a Mac program for macOS 11 and the load commands that the checks read."""
    def command(number: int, head: bytes, name: str) -> bytes:
        data = head + name.encode() + b"\0"
        data += b"\0" * (-len(data) % 8)
        return struct.pack("<II", number, 8 + len(data)) + data

    commands = [struct.pack("<6I", 0x32, 24, 1, 11 << 16, 26 << 16, 0)]
    for number, names in ((0xC, libraries), (0x80000018, weak)):
        commands += [command(number, struct.pack("<4I", 24, 0, 0, 0), name) for name in names]
    header = struct.pack("<4sIIIIIII", b"\xcf\xfa\xed\xfe", arch, 0, 2, len(commands), sum(map(len, commands)), 0, 0)
    return header + b"".join(commands) + inside


class Programs(unittest.TestCase):
    def test_imports_of_a_windows_program(self) -> None:
        program = windows_program("KERNEL32.dll", "VCRUNTIME140.dll", late=("dwmapi.dll",))
        self.assertEqual(package_demos.windows_imports(program), {"kernel32.dll", "vcruntime140.dll", "dwmapi.dll"})
        for damaged in (b"", b"MZ", program[:0x80], linux_program()):
            with self.assertRaises(PackageError):
                package_demos.windows_imports(damaged)

    def test_libraries_of_a_linux_program(self) -> None:
        program = linux_program("libc.so.6", "is_empty()libX11.so.6libX11.so/usr/lib", "libstdc++.so.6", "libodd.so")
        self.assertEqual(package_demos.linux_libraries(program), {"libc.so.6", "libX11.so.6", "libstdc++.so.6", "libodd.so"})
        self.assertEqual(package_demos.glibc_version(program), (2, 39))
        for texts, wanted in (("libControlsXkbOpenDisplayXSetOMValueslibXi.so.6libXi.so", "libXi.so.6"),
                              ("libControlsXkbOpenDisplaylibXi.so", "libXi.so"),
                              ("libControlslibXinerama.so.1libXinerama.so", "libXinerama.so.1"),
                              ("libControlslibvulkan.so.2", "libControlslibvulkan.so.2"),
                              ("libControlslibodd.so.6", "libControlslibodd.so.6"), ("libXi.so.7", "libXi.so.7")):
            self.assertEqual(package_demos.linux_libraries(linux_program(texts)), {wanted}, texts)

    def test_libraries_and_system_of_a_mac_program(self) -> None:
        program = mac_program("/usr/lib/libSystem.B.dylib", weak=("/System/Library/Frameworks/Metal.framework/Metal",))
        self.assertEqual(package_demos.mac_libraries(program),
                         {"/usr/lib/libSystem.B.dylib", "/System/Library/Frameworks/Metal.framework/Metal"})
        self.assertEqual(package_demos.mac_version(program), (11, 0))
        for damaged in (b"", linux_program(), program[:40], program[:-8]):
            with self.assertRaises(PackageError):
                package_demos.mac_libraries(damaged)

    def problems(self, data: bytes, system: str = "windows") -> list[str]:
        notices = demo_notices.Notices([Component("itoa", "1.0.18")], [], COMMIT)
        return package_demos.program_problems({"x": data}, system, notices)

    def test_a_sound_program_has_no_problem(self) -> None:
        inside = (rb"C:\Users\runneradmin\.cargo\registry\src\index.crates.io-1949cf8c6b5b557f\itoa-1.0.18\src\lib.rs"
                  + f"/rustc/{COMMIT}/library/core".encode())
        self.assertEqual(self.problems(windows_program("kernel32.dll", "api-ms-win-crt-heap-l1-1-0.dll", inside=inside)), [])
        self.assertEqual(self.problems(linux_program("libc.so.6", inside=b"/home/runner/x\0"), "linux"), [])
        self.assertEqual(self.problems(mac_program("/usr/lib/libobjc.A.dylib", inside=b"/Users/runner/x\0"), "macos"), [])

    def test_only_a_path_of_the_registry_names_a_package(self) -> None:
        """What docs/CI.md says of this check: it sees no other package."""
        paths = {b"/registry/src/index.crates.io-1949cf8c6b5b557f/ring-0.17.14/src/lib.rs": {("ring", "0.17.14")},
                 b"/git/checkouts/ring-1949cf8c6b5b557f/a31b86b/src/lib.rs": set(), b"/home/runner/ring/src/lib.rs": set(),
                 b"ring 0.17.14": set()}
        for path, wanted in paths.items():
            self.assertEqual(package_demos.crates_inside(linux_program(inside=path)), wanted, path)

    def test_what_is_wrong_with_a_program(self) -> None:
        for data, system, wanted in (
                (windows_program("kernel32.dll", "strange.dll"), "windows", "strange.dll"),
                (windows_program("kernel32.dll", console=True), "windows", "console window"),
                (linux_program("libstrange.so.3"), "linux", "libstrange.so.3"),
                (linux_program("libvulkan.so.2"), "linux", "libvulkan.so.2"),
                (mac_program("/opt/homebrew/lib/libpng16.16.dylib"), "macos", "libpng16.16.dylib"),
                (mac_program(weak=("@rpath/libodd.dylib",)), "macos", "@rpath/libodd.dylib"),
                (mac_program(inside=b"/Users/somebody/x"), "macos", "1 paths of the account"),
                (linux_program(inside=b"/home/somebody/x"), "linux", "1 paths of the account"),
                (windows_program(inside=rb"c:\users\somebody\x"), "windows", "1 paths of the account"),
                (linux_program(inside=b"index.crates.io-1949cf8c6b5b557f/ring-0.17.14/src"), "linux", "ring 0.17.14"),
                (linux_program(inside=b"/rustc/" + b"ab" * 20 + b"/library"), "linux", "another Rust toolchain")):
            problems = self.problems(data, system)
            self.assertEqual(len(problems), 1, problems)
            self.assertIn(wanted, problems[0])
            self.assertNotIn("somebody", problems[0])


class Packages(unittest.TestCase):
    SYMBOLS = b"\0demo_function_symbol"

    def setUp(self) -> None:
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)
        self.notices = demo_notices.Notices([Component("itoa", "1.0.18", "MIT", texts=[("LICENSE", MIT)])], [], COMMIT)
        self.strip = mock.Mock(side_effect=self.strip_symbols)
        self.signature = mock.Mock(return_value=None)

    def strip_symbols(self, command: list, **_: object) -> mock.Mock:
        """The tests use short headers instead of complete ELF files."""
        self.assertEqual(command[:2], ["strip", "--strip-all"])
        path = Path(command[2])
        self.assertNotEqual(path.parent, self.folder / "built")
        data = path.read_bytes()
        self.assertTrue(data.endswith(self.SYMBOLS))
        path.write_bytes(data.removesuffix(self.SYMBOLS))
        return mock.Mock(returncode=0)

    def programs(self, system: str, leave_out: str | None = None) -> Path:
        folder = self.folder / "built"
        if system == "macos":
            for demo in package_demos.DEMOS:
                contents = self.folder / "apps" / demo.name / f"{demo.title}.app/Contents"
                for name, data in {f"MacOS/{demo.name}": mac_program("/usr/lib/libSystem.B.dylib"), "Info.plist": b"<plist/>",
                                   "Resources/AppIcon.icns": b"icns\xff"}.items():
                    if demo.name != leave_out:
                        (contents / name).parent.mkdir(parents=True, exist_ok=True)
                        (contents / name).write_bytes(data)
            return self.folder / "built"
        folder.mkdir(exist_ok=True)
        for demo in package_demos.DEMOS:
            if demo.name != leave_out:
                data = (windows_program("kernel32.dll", "msvcp140.dll") if system == "windows"
                        else linux_program("libc.so.6", "libfontconfig.so.1", inside=self.SYMBOLS))
                (folder / package_demos.program_name(demo.name, system)).write_bytes(data)
        return folder

    def pack(self, system: str, output: str = "dist", leave_out: str | None = None, test_package: bool = False) -> Path:
        options = argparse.Namespace(
            system=system, arch="aarch64" if system == "macos" else "x86_64", apps=self.folder / "apps", programs=self.programs(system, leave_out), skia_libraries=self.folder,
            output=self.folder / output, built_with=[], offline=True, commit=COMMIT, epoch=1_700_000_000,
            test_package=test_package)
        with mock.patch.object(demo_notices, "collect", return_value=self.notices), \
                mock.patch.object(package_demos, "signature_problem", self.signature), \
                mock.patch.object(package_demos.subprocess, "run", self.strip), \
                contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            return package_demos.pack(options)

    def check(self, archive: Path, name: str = "unpacked") -> list[str]:
        with mock.patch.object(package_demos, "signature_problem", self.signature), \
                contextlib.redirect_stdout(io.StringIO()):
            return package_demos.check(argparse.Namespace(archive=archive, unpack=self.folder / name, render=False))

    def test_only_the_linux_copies_lose_symbols(self) -> None:
        self.pack("windows")
        self.strip.assert_not_called()
        archive = self.pack("linux")
        self.assertEqual(self.strip.call_count, len(package_demos.DEMOS))
        self.assertEqual(self.check(archive), [])
        folder = next((self.folder / "unpacked").iterdir())
        for demo in package_demos.DEMOS:
            original = (self.folder / "built" / demo.name).read_bytes()
            self.assertTrue(original.endswith(self.SYMBOLS))
            self.assertEqual((folder / demo.name).read_bytes(), original.removesuffix(self.SYMBOLS))
        self.assertIn(MIT, (folder / package_demos.NOTICES).read_text(encoding="utf-8"))

    def test_mac_apps_are_packed_as_they_are(self) -> None:
        archive = self.pack("macos")
        self.strip.assert_not_called()
        self.assertEqual(self.signature.call_count, len(package_demos.DEMOS))
        self.assertEqual(self.check(archive), [])
        folder = next((self.folder / "unpacked").iterdir())
        self.assertEqual({path.name for path in folder.iterdir()},
                         {f"{demo.title}.app" for demo in package_demos.DEMOS} | set(package_demos.TEXTS))
        for demo in package_demos.DEMOS:
            built = self.folder / "apps" / demo.name / f"{demo.title}.app"
            self.assertEqual(package_demos.app_files(folder / f"{demo.title}.app"), package_demos.app_files(built))
        program = folder / "Notes.app/Contents/MacOS/notes"
        if os.name == "posix":
            self.assertTrue(os.access(program, os.X_OK))
            program.chmod(0o644)
            self.assertFalse(os.access(folder / "Notes.app/Contents/Info.plist", os.X_OK))

    def test_what_stops_mac_apps(self) -> None:
        with self.assertRaisesRegex(PackageError, "Motion.app: is not among"):
            self.pack("macos", leave_out="motion")
        self.signature.return_value = "Notes.app: its signature does not hold"
        with self.assertRaisesRegex(PackageError, "signature does not hold"):
            self.pack("macos")
        self.signature.return_value = None
        plist = self.folder / "apps/notes/Notes.app/Contents/Info.plist"
        plist.write_text(f"<string>{ROOT}</string>", encoding="utf-8")
        with mock.patch.object(Packages, "programs", lambda *_: self.folder / "built"), \
                self.assertRaisesRegex(PackageError, "Info.plist: names a folder of this machine"):
            self.pack("macos")
        self.assertFalse((self.folder / "dist").exists())

    def test_strip_errors_stop_packing_even_a_test_package(self) -> None:
        for failure in (FileNotFoundError("strip"), [mock.Mock(returncode=1, stderr="bad file")]):
            self.strip.side_effect = failure
            with self.assertRaisesRegex(PackageError, "components-gallery.*strip"):
                self.pack("linux", test_package=True)
            self.assertFalse((self.folder / "dist").exists())

    def test_the_checks_cover_both_sides_of_stripping(self) -> None:
        self.SYMBOLS = b"\0libunknown.so.1"
        with self.assertRaisesRegex(PackageError, "libunknown.so.1"):
            self.pack("linux")

        def unexpected_output(command: list, **_: object) -> mock.Mock:
            Path(command[2]).write_bytes(linux_program("libunexpected.so.3"))
            return mock.Mock(returncode=0)

        self.SYMBOLS = Packages.SYMBOLS
        self.strip.side_effect = unexpected_output
        with self.assertRaisesRegex(PackageError, "libunexpected.so.3"):
            self.pack("linux")

    def test_an_archive_for_each_system(self) -> None:
        for system, wanted in (("windows", "msvcp140.dll"), ("linux", "libfontconfig1"), ("macos", "macOS 11 or later")):
            archive = self.pack(system)
            self.assertEqual(self.check(archive, system), [])
            again = self.pack(system, output="again")
            self.assertEqual(archive.read_bytes(), again.read_bytes())
            text = next((self.folder / system).glob("*/README.txt")).read_text(encoding="utf-8")
            self.assertIn(COMMIT, text)
            self.assertNotIn("TEST PACKAGE", text)
            self.assertIn(wanted, text)
            self.assertIn(f"for {package_demos.SYSTEM_NAMES[system]} (", text)
            for demo in package_demos.DEMOS:
                self.assertIn(package_demos.item_name(demo, system), text)
            self.assertLessEqual(max(map(len, text.splitlines())), 90)

    def test_the_readme_names_the_folders_that_programs_make(self) -> None:
        for system, wanted in (("windows", ["%APPDATA%\\dev.example.notes", "%APPDATA%\\dev.example.settings"]),
                               ("linux", ["~/.local/share/dev.example.notes", "~/.config/dev.example.settings"]),
                               ("macos", ["~/Library/Application Support/dev.example.notes",
                                          "~/Library/Application Support/dev.example.settings"])):
            archive = self.pack(system)
            self.assertEqual(self.check(archive, system), [])
            text = next((self.folder / system).glob("*/README.txt")).read_text(encoding="utf-8")
            for folder in wanted:
                self.assertIn(f"    {folder}\n", text)
        self.assertEqual(package_demos.kept("linux", [demo for demo in package_demos.DEMOS if not demo.keeps]), "")

    def test_drawing_leaves_the_users_folders_alone(self) -> None:
        def run(command: list[str], cwd: Path, env: dict[str, str], **_: object) -> mock.Mock:
            Path(env["DIV_RENDER_PNG"]).write_bytes(b"\x89PNG\r\n\x1a\n")
            started[Path(command[0]).stem] = command[1:]
            return mock.Mock(returncode=0)

        started: dict[str, list[str]] = {}
        archive = self.pack("windows")
        with mock.patch.object(package_demos.subprocess, "run", side_effect=run), \
                contextlib.redirect_stdout(io.StringIO()):
            options = argparse.Namespace(archive=archive, unpack=self.folder / "drawn", render=True)
            self.assertEqual(package_demos.check(options), [])
        self.assertEqual(started.keys(), {demo.name for demo in package_demos.DEMOS})
        for demo in package_demos.DEMOS:
            wanted = [str(self.folder / "drawn" / "kept" / demo.keeps)] if demo.keeps else []
            self.assertEqual(started[demo.name], wanted)

    def test_the_skia_of_the_build_is_found(self) -> None:
        with self.assertRaisesRegex(PackageError, "0 different Skias"):
            package_demos.built_skia(self.folder)
        folders = [self.folder / f"build/skia-bindings-{number}/out/skia" for number in range(2)]
        folders.append(self.folder / "build/skia-bindings/hash/out/skia")
        for folder in folders:
            folder.mkdir(parents=True)
            (folder / "libskia.a").touch()
        self.assertIn(package_demos.built_skia(self.folder), folders)
        (folders[2] / "libpng.a").touch()
        with self.assertRaisesRegex(PackageError, "2 different Skias"):
            package_demos.built_skia(self.folder)

    def test_a_missing_program_stops_the_packaging(self) -> None:
        with self.assertRaisesRegex(PackageError, "motion.exe: is not among"):
            self.pack("windows", leave_out="motion")
        self.assertFalse((self.folder / "dist").exists())

    def test_a_pending_text_stops_the_packaging(self) -> None:
        self.notices.problems.append("itoa 1.0.18: its licence texts wait for a decision")
        with self.assertRaisesRegex(PackageError, "wait for a decision"):
            self.pack("linux")

    def test_only_an_open_decision_about_the_programs_stops_the_packaging(self) -> None:
        rows = [OpenRow("Patterns", "LicenseRef-a", True), OpenRow("npm tool 1.0.0", "MPL-2.0", False)]
        self.notices.open_elsewhere = demo_notices.open_decisions(rows[1:], set(), set())[1]
        self.assertEqual(len(self.notices.open_elsewhere), 1)
        self.assertEqual(self.check(self.pack("windows")), [])
        self.notices.problems += demo_notices.open_decisions(rows, set(), set())[0]
        with self.assertRaisesRegex(PackageError, "Patterns: its licence LicenseRef-a waits") as caught:
            self.pack("windows", output="again")
        self.assertNotIn("npm tool", str(caught.exception))
        self.assertFalse((self.folder / "again").exists())

    def test_a_test_package_says_what_is_wrong(self) -> None:
        archive = self.pack("windows", leave_out="motion", test_package=True)
        self.assertTrue(archive.name.endswith("-TEST.zip"))
        self.assertEqual(self.check(archive), [])
        text = next((self.folder / "unpacked").glob("*/README.txt")).read_text(encoding="utf-8")
        self.assertIn("NOT FOR SHARING", text)
        self.assertIn("- motion.exe: is not among the built programs", text)

    def test_a_text_with_a_local_folder_stops_the_packaging(self) -> None:
        for folder in (str(ROOT), str(ROOT).replace("\\", "/"), str(Path.home()).replace("\\", "\\\\")):
            self.notices.components[0].texts = [("LICENSE", f"see {folder} for more")]
            with self.assertRaisesRegex(PackageError, "names a folder of this machine"):
                self.pack("windows")

    def test_an_existing_archive_is_not_replaced(self) -> None:
        self.pack("linux")
        with self.assertRaisesRegex(PackageError, "already in the output folder"):
            self.pack("linux")

    def test_a_changed_archive_is_noticed(self) -> None:
        archive = self.pack("windows")
        names = {f"div-demos-{package_demos.version(ROOT)}-windows-x86_64/{name}": name for name in ("README.txt", "x.dll")}
        package_demos.write_archive(archive, next(iter(names)).split("/")[0], {name: b"x" for name in names.values()},
                                    set(), 1_700_000_000)
        problems = " / ".join(self.check(archive))
        self.assertIn("the SHA-256 sum is wrong", problems)
        self.assertIn("LICENSE", problems)
        self.assertIn("motion.exe", problems)
        self.assertIn("not expected: x.dll", problems)


class Repository(unittest.TestCase):
    """The list of demos agrees with the rest of the repository."""

    def test_apps_have_their_display_name_and_the_div_icon(self) -> None:
        for demo in package_demos.DEMOS:
            with self.subTest(demo=demo.name):
                folder = ROOT / "examples/rust" / demo.name
                package = tomllib.loads((folder / "Cargo.toml").read_text(encoding="utf-8"))["package"]
                div = package["metadata"]["div"]
                self.assertEqual(div["name"], demo.title)
                self.assertTrue((folder / div["icon"]).samefile(ROOT / "brand/icon/app-icon-512.png"))
                build = folder / package.get("build", "build.rs")
                if not build.samefile(ROOT / "examples/rust/demo_build.rs"):
                    self.assertEqual(build.read_text(encoding="utf-8").strip(), 'include!("../demo_build.rs");')

    def test_each_demo_is_an_example_and_in_the_guide(self) -> None:
        guide = (ROOT / "docs/demos.md").read_text(encoding="utf-8")
        for demo in package_demos.DEMOS:
            manifest = tomllib.loads((ROOT / f"examples/rust/{demo.name}/Cargo.toml").read_text(encoding="utf-8"))
            self.assertEqual(manifest["package"]["name"], demo.name)
            self.assertLessEqual({"windows", "linux", "macos"}, manifest["features"].keys())
            self.assertIn(f"(`{demo.name}`)", guide)

    def test_a_demo_that_keeps_files_says_so(self) -> None:
        for demo in package_demos.DEMOS:
            source = (ROOT / f"examples/rust/{demo.name}/src/main.rs").read_text(encoding="utf-8")
            self.assertEqual("paths::" in source, bool(demo.keeps), demo.name)
            if demo.keeps:
                self.assertIn(f'"{demo.folder}"', source)
                self.assertIn(f'.join("{demo.keeps}")', source)

    def test_the_workflow_builds_each_demo(self) -> None:
        workflow = (ROOT / ".github/workflows/demo-package.yml").read_text(encoding="utf-8")
        names = re.search(r"^  DEMOS: >-\n((?:    .*\n)+)", workflow, re.M)[1].split()
        self.assertEqual(sorted(names), sorted(demo.name for demo in package_demos.DEMOS))
        hosts = re.findall(r"^ +host: (\S+)\n +system: (\S+)$", workflow, re.M)
        self.assertCountEqual(hosts, [(package_demos.native_target.target(system, arch), system)
                                      for system, arch in package_demos.native_target.HOSTS])
        # The same target supplies the notices before the build and the programs after it.
        steps = [workflow.index('package_demos.py texts --system "$SYSTEM" --arch "$ARCH"'),
                 workflow.index("cargo build"),
                 workflow.index('package_demos.py pack --system "$SYSTEM" --arch "$ARCH"')]
        self.assertEqual(steps, sorted(steps))


if __name__ == "__main__":
    unittest.main()
