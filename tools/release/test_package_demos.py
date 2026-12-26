"""Tests of tools/release/package_demos.py and demo_notices.py.

    python -m unittest tools.release.test_package_demos

They build no program: small files with the headers of one stand in.
"""

from __future__ import annotations

import argparse
import contextlib
import io
import re
import struct
import tempfile
import tomllib
import unittest
from pathlib import Path
from unittest import mock

from tools.release import demo_notices, package_demos
from tools.release.demo_notices import ROOT, Component, Decision, NoticeError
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
    return b"\x7fELF\x02\x01\x01\0\0" + b"\0".join(map(str.encode, libraries)) + b"\0GLIBC_2.9\0GLIBC_2.39\0" + inside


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


class SkiaLibraries(unittest.TestCase):
    """The native libraries in Skia's build."""

    def setUp(self) -> None:
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)
        self.decisions = demo_notices.load_decisions()

    def libraries(self, *names: str) -> Path:
        for name in names:
            (self.folder / name).touch()
        return self.folder

    def test_each_library_brings_its_text(self) -> None:
        out = self.libraries("libskia.a", "libskshaper.a", "libpng.a", "libjpeg.a", "libjpeg12.a", "libskia-bindings.a",
                             "icudtl.dat")
        found, problems = demo_notices.skia_components(out, None, self.decisions, ROOT)
        self.assertEqual([entry.name for entry in found], ["libjpeg-turbo", "libpng", "Skia"])
        self.assertTrue(all(body for entry in found for _, body in entry.texts))
        self.assertEqual(problems, [])

    def test_an_unknown_library_stops_the_packaging(self) -> None:
        with self.assertRaisesRegex(NoticeError, "mystery.lib"):
            demo_notices.skia_components(self.libraries("skia.lib", "mystery.lib"), None, self.decisions, ROOT)

    def test_a_folder_without_skia_stops_the_packaging(self) -> None:
        with self.assertRaisesRegex(NoticeError, "no Skia"):
            demo_notices.skia_components(self.libraries("png.lib"), None, self.decisions, ROOT)

    def test_icus_text_comes_from_skias_sources(self) -> None:
        out = self.libraries("skia.lib", "icu.lib")
        _, problems = demo_notices.skia_components(out, None, self.decisions, ROOT)
        self.assertTrue(any("text is missing" in problem for problem in problems))
        source = self.folder / "source"
        (source / "third_party/externals/icu").mkdir(parents=True)
        (source / "third_party/externals/icu/LICENSE").write_text("a stand-in")
        found, problems = demo_notices.skia_components(out, source, self.decisions, ROOT)
        self.assertEqual(found[0].texts[0][1], "a stand-in")
        self.assertFalse(any("text is missing" in problem for problem in problems))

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
            elif decision.name != "ICU":
                self.assertIn(key, locked)
            if decision.name != "ICU":
                for file in decision.files:
                    self.assertTrue((ROOT / file).is_file(), file)

    def test_an_unknown_status_is_refused(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "texts.toml"
            path.write_text('[[text]]\nname="a"\nversion="1"\nlicence="MIT"\nfiles=[]\nstatus="fine"\nnote=""\n')
            with self.assertRaisesRegex(NoticeError, "unknown status"):
                demo_notices.load_decisions(path)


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

    def problems(self, data: bytes, system: str = "windows") -> list[str]:
        notices = demo_notices.Notices([Component("itoa", "1.0.18")], [], COMMIT)
        return package_demos.program_problems({"x": data}, system, notices)

    def test_a_sound_program_has_no_problem(self) -> None:
        inside = (rb"C:\Users\runneradmin\.cargo\registry\src\index.crates.io-1949cf8c6b5b557f\itoa-1.0.18\src\lib.rs"
                  + f"/rustc/{COMMIT}/library/core".encode())
        self.assertEqual(self.problems(windows_program("kernel32.dll", "api-ms-win-crt-heap-l1-1-0.dll", inside=inside)), [])
        self.assertEqual(self.problems(linux_program("libc.so.6", inside=b"/home/runner/x\0"), "linux"), [])

    def test_what_is_wrong_with_a_program(self) -> None:
        for data, system, wanted in (
                (windows_program("kernel32.dll", "strange.dll"), "windows", "strange.dll"),
                (windows_program("kernel32.dll", console=True), "windows", "console window"),
                (linux_program("libstrange.so.3"), "linux", "libstrange.so.3"),
                (linux_program(inside=b"/home/somebody/x"), "linux", "1 paths of the account"),
                (windows_program(inside=rb"c:\users\somebody\x"), "windows", "1 paths of the account"),
                (linux_program(inside=b"index.crates.io-1949cf8c6b5b557f/ring-0.17.14/src"), "linux", "ring 0.17.14"),
                (linux_program(inside=b"/rustc/" + b"ab" * 20 + b"/library"), "linux", "another Rust toolchain")):
            problems = self.problems(data, system)
            self.assertEqual(len(problems), 1, problems)
            self.assertIn(wanted, problems[0])
            self.assertNotIn("somebody", problems[0])


class Packages(unittest.TestCase):
    def setUp(self) -> None:
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)
        self.notices = demo_notices.Notices([Component("itoa", "1.0.18", "MIT", texts=[("LICENSE", MIT)])], [], COMMIT)

    def programs(self, system: str, leave_out: str | None = None) -> Path:
        folder = self.folder / "built"
        folder.mkdir(exist_ok=True)
        for demo in package_demos.DEMOS:
            if demo.name != leave_out:
                data = (windows_program("kernel32.dll", "msvcp140.dll") if system == "windows"
                        else linux_program("libc.so.6", "libfontconfig.so.1"))
                (folder / package_demos.program_name(demo.name, system)).write_bytes(data)
        return folder

    def pack(self, system: str, output: str = "dist", leave_out: str | None = None, test_package: bool = False) -> Path:
        options = argparse.Namespace(
            system=system, programs=self.programs(system, leave_out), skia_libraries=self.folder, skia_source=None,
            output=self.folder / output, built_with=[], offline=True, commit=COMMIT, epoch=1_700_000_000,
            test_package=test_package)
        with mock.patch.object(demo_notices, "collect", return_value=self.notices), \
                contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            return package_demos.pack(options)

    def check(self, archive: Path, name: str = "unpacked") -> list[str]:
        with contextlib.redirect_stdout(io.StringIO()):
            return package_demos.check(argparse.Namespace(archive=archive, unpack=self.folder / name, render=False))

    def test_an_archive_for_each_system(self) -> None:
        for system, wanted in (("windows", "vcruntime"), ("linux", "libfontconfig1")):
            archive = self.pack(system)
            self.assertEqual(self.check(archive, system), [])
            again = self.pack(system, output="again")
            self.assertEqual(archive.read_bytes(), again.read_bytes())
            text = next((self.folder / system).glob("*/README.txt")).read_text(encoding="utf-8")
            self.assertIn(COMMIT, text)
            self.assertNotIn("TEST PACKAGE", text)
            self.assertIn("libfontconfig1" if system == "linux" else "msvcp140.dll", text)
            for demo in package_demos.DEMOS:
                self.assertIn(package_demos.program_name(demo.name, system), text)
            self.assertLessEqual(max(map(len, text.splitlines())), 90)

    def test_the_skia_of_the_build_is_found(self) -> None:
        with self.assertRaisesRegex(PackageError, "0 different Skias"):
            package_demos.built_skia(self.folder)
        folders = [self.folder / f"build/skia-bindings-{number}/out/skia" for number in range(3)]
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

    def test_each_demo_is_an_example_and_in_the_guide(self) -> None:
        guide = (ROOT / "docs/demos.md").read_text(encoding="utf-8")
        for demo in package_demos.DEMOS:
            manifest = tomllib.loads((ROOT / f"examples/rust/{demo.name}/Cargo.toml").read_text(encoding="utf-8"))
            self.assertEqual(manifest["package"]["name"], demo.name)
            self.assertLessEqual({"windows", "linux"}, manifest["features"].keys())
            self.assertIn(f"(`{demo.name}`)", guide)

    def test_the_workflow_builds_each_demo(self) -> None:
        workflow = (ROOT / ".github/workflows/demo-package.yml").read_text(encoding="utf-8")
        names = re.search(r"^  DEMOS: >-\n((?:    .*\n)+)", workflow, re.M)[1].split()
        self.assertEqual(sorted(names), sorted(demo.name for demo in package_demos.DEMOS))


if __name__ == "__main__":
    unittest.main()
