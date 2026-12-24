"""Tests for tools/ci/skia_ninja.py, against a small ninja and compiler of their own."""

from __future__ import annotations

import contextlib
import io
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from tools.ci import skia_ninja

TARGETS = ("skparagraph", "skia")

# Stands in for ninja, the compiler and ar. A library's bytes follow from the
# ninja files and every input, as a real one's do, and from nothing else.
FAKE_NINJA = r'''
import hashlib, os, sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
arguments = sys.argv[1:]
if arguments[:1] == ["--version"]:
    print("1.13.0")
    sys.exit(0)
if arguments[:1] == ["-C"]:
    os.chdir(arguments[1])
    targets = arguments[2:]
else:
    targets = []
sources = Path("sources.txt").read_text().splitlines() if Path("sources.txt").exists() else []
headers = Path("headers.txt").read_text().splitlines() if Path("headers.txt").exists() else []
if arguments[:2] == ["-t", "inputs"]:
    phantom = ["../../../source/none"] if (HERE / "phantom").exists() else []
    print("\n".join(["obj/a.o", *sources, *phantom]))
elif arguments[:2] == ["-t", "deps"]:
    state = "STALE" if (HERE / "stale").exists() else "VALID"
    print(f"obj/a.o: #deps {len(headers)}, deps mtime 1 ({state})")
    print("\n".join(f"    {name}" for name in headers))
    print()
elif (HERE / "fail").exists():
    sys.exit(7)
elif targets:
    with (HERE / "runs").open("a") as runs:
        runs.write(" ".join(arguments) + "\n")
    digest = hashlib.sha256()
    for path in [*sorted(Path(".").rglob("*.ninja")), *map(Path, sources), *map(Path, headers)]:
        digest.update(path.read_bytes())
    if (HERE / "unstable").exists():
        digest.update((HERE / "runs").read_bytes())
    for target in targets:
        Path(f"lib{target}.a").write_bytes(target.encode() + digest.digest())
    if (HERE / "regenerate").exists():
        Path("obj/skia.ninja").write_text("changed")
else:
    sys.exit(9)
'''


class SkiaNinjaTest(unittest.TestCase):
    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        # Resolved, because the temporary directory can be an alias.
        self.base = Path(temporary.name).resolve()
        self.start("one")
        real_output = skia_ninja.output_of

        def output_of(command: list[str], cwd: Path | None = None) -> tuple[str, str]:
            name = Path(command[0]).stem
            if name in self.versions:
                return f"{self.versions[name]}\n", ""
            return real_output(command, cwd)

        patch = mock.patch.object(skia_ninja, "output_of", output_of)
        patch.start()
        self.addCleanup(patch.stop)
        which = mock.patch.object(skia_ninja.shutil, "which", lambda name, path=None: name if Path(name).is_file() else None)
        which.start()
        self.addCleanup(which.stop)

    def start(self, name: str) -> None:
        """A machine of its own for one case: sources, headers, tools and an empty store."""
        self.tmp = self.base / name
        self.root = self.tmp / "cache"
        self.write("fake/ninja.py", FAKE_NINJA)
        self.write("source/a.src", "int a;")
        self.write("source/a.inc", "extern int a;")
        self.write("system/stdio.h", "int puts(const char*);")
        for tool in ("clang++", "ar"):
            self.write(f"tools/{tool}", f"{tool} 18.1.3").chmod(0o755)
        self.versions = {"clang++": "clang version 18.1.3", "ar": "GNU ar 2.42"}
        self.fake = [sys.executable, str(self.tmp / "fake" / "ninja.py")]

    def tell_ninja(self, what: str) -> None:
        """Switch one of the fake ninja's faults on."""
        (self.tmp / "fake" / what).touch()

    def write(self, name: str, text: str) -> Path:
        path = self.tmp / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8", newline="\n")
        return path

    def gn(self, name: str, optimisation: str = "-O0") -> Path:
        """What GN leaves in a fresh OUT_DIR, at the same depth for every build."""
        directory = self.tmp / "target" / name / "skia"
        tools = (self.tmp / "tools").as_posix()
        self.write(f"target/{name}/skia/args.gn", f'extra_cflags = [ "{optimisation}" ]\n')
        self.write(f"target/{name}/skia/build.ninja", "subninja toolchain.ninja\n")
        self.write(
            f"target/{name}/skia/toolchain.ninja",
            f'rule cxx\n  command =  "{tools}/clang++" -MD ${{cflags}} -c ${{in}} -o ${{out}}\n'
            "rule stamp\n  command = touch ${out}\n"
            f'rule alink\n  command =  python3 "../rm.py" "${{out}}" && "{tools}/ar" rcs ${{out}}\n',
        )
        self.write(f"target/{name}/skia/obj/skia.ninja", f"cflags = -O3 {optimisation} -O2\n")
        self.write(f"target/{name}/skia/sources.txt", "../../../source/a.src\n")
        self.write(f"target/{name}/skia/headers.txt", f"../../../source/a.inc\n{self.tmp.as_posix()}/system/stdio.h\n")
        return directory

    def build(self, directory: Path, targets: tuple[str, ...] = TARGETS, audit: bool = False) -> int:
        return skia_ninja.run(self.fake, self.root, audit, ["-C", str(directory), *targets])

    def compiles(self) -> int:
        runs = self.tmp / "fake" / "runs"
        return len(runs.read_text().splitlines()) if runs.exists() else 0

    def records(self) -> list[dict]:
        return [json.loads(line) for line in (self.root / "builds.jsonl").read_text(encoding="utf-8").splitlines()]

    def archives(self) -> list[Path]:
        return sorted((self.root / "store").glob("*/*"))

    def assert_libraries(self, directory: Path, expected: Path) -> None:
        for target in TARGETS:
            name = f"lib{target}.a"
            self.assertEqual((directory / name).read_bytes(), (expected / name).read_bytes())

    def test_the_same_build_is_compiled_once(self) -> None:
        first, second = self.gn("a"), self.gn("b")
        self.assertEqual(self.build(first), 0)
        self.assertEqual(self.build(second), 0)
        self.assertEqual(self.compiles(), 1)
        self.assert_libraries(second, first)
        self.assertEqual([record["result"] for record in self.records()], ["compiled", "restored"])

    def test_any_difference_compiles_from_source(self) -> None:
        def nothing() -> None:
            pass

        def remove_header() -> None:
            (self.tmp / "system/stdio.h").unlink()

        cases = [
            ("the optimisation level", nothing, "-O3", TARGETS, "ninja obj/skia.ninja"),
            ("a compiler's content", lambda: self.write("tools/clang++", "other"), "-O0", TARGETS, "clang++"),
            ("a compiler's version", lambda: self.versions.update({"clang++": "18.1.4"}), "-O0", TARGETS, "clang++"),
            ("a system header", lambda: self.write("system/stdio.h", "int puts();"), "-O0", TARGETS, "stdio.h"),
            ("a Skia header", lambda: self.write("source/a.inc", "extern long a;"), "-O0", TARGETS, "a.inc"),
            ("a Skia source", lambda: self.write("source/a.src", "long a;"), "-O0", TARGETS, "a.src"),
            ("a header that is gone", remove_header, "-O0", TARGETS, "stdio.h"),
            ("the libraries asked for", nothing, "-O0", ("skia",), "targets"),
        ]
        for case, change, optimisation, targets, reason in cases:
            with self.subTest(case):
                self.start(case)
                self.assertEqual(self.build(self.gn("a")), 0)
                change()
                second = self.gn("b", optimisation)
                if change is remove_header:
                    # The source build no longer reads it either.
                    self.write("target/b/skia/headers.txt", "../../../source/a.inc\n")
                self.assertEqual(self.build(second, targets), 0)
                self.assertEqual(self.compiles(), 2)
                record = self.records()[1]
                self.assertEqual(record["result"], "compiled")
                self.assertIn(reason, "; ".join(record["reasons"]))

    def test_a_compiler_variable_compiles_from_source(self) -> None:
        with mock.patch.dict(os.environ):
            os.environ.pop("CPATH", None)
            self.assertEqual(self.build(self.gn("a")), 0)
            os.environ["CPATH"] = "/opt/include"
            self.assertEqual(self.build(self.gn("b")), 0)
        self.assertEqual(self.compiles(), 2)
        self.assertIn("environment CPATH", self.records()[1]["reasons"][0])

    def test_archives_for_different_headers_live_side_by_side(self) -> None:
        self.build(self.gn("a"))
        self.write("system/stdio.h", "int puts();")
        self.build(self.gn("b"))
        self.write("system/stdio.h", "int puts(const char*);")
        self.build(self.gn("c"))
        self.assertEqual([record["result"] for record in self.records()], ["compiled", "compiled", "restored"])
        self.assertEqual(len(self.archives()), 2)

    def test_a_damaged_archive_is_never_used(self) -> None:
        first = self.gn("a")
        self.build(first)
        (self.archives()[0] / "libskia.a").write_bytes(b"damaged")
        second = self.gn("b")
        self.assertEqual(self.build(second), 0)
        self.assertEqual(self.compiles(), 2)
        self.assert_libraries(second, first)
        self.assertIn("damaged", self.records()[1]["reasons"][0])
        # The source build replaced it.
        self.assertEqual(self.build(self.gn("c")), 0)
        self.assertEqual(self.compiles(), 2)

    def test_a_library_missing_from_an_archive_leaves_none_behind(self) -> None:
        self.build(self.gn("a"))
        archive = self.archives()[0]
        (archive / "libskparagraph.a").unlink()
        directory = self.gn("b")
        with self.assertRaises(skia_ninja.Problem):
            skia_ninja.restore(archive, directory)
        self.assertEqual(skia_ninja.library_names(directory), [])

    def test_an_unreadable_manifest_compiles_from_source(self) -> None:
        self.build(self.gn("a"))
        manifest = self.archives()[0] / skia_ninja.MANIFEST
        for text in ("{", "[]", "{}", '{"identity": {}, "inputs": {}, "libraries": {}, "compiled": {}}'):
            with self.subTest(text):
                manifest.write_text(text, encoding="utf-8")
                before = self.compiles()
                directory = self.gn(f"b{before}")
                self.assertEqual(self.build(directory), 0)
                self.assertEqual(self.compiles(), before + 1)

    def test_a_failed_compile_keeps_its_status_and_stores_nothing(self) -> None:
        self.tell_ninja("fail")
        self.assertEqual(self.build(self.gn("a")), 7)
        self.assertEqual(self.archives(), [])
        self.assertEqual(self.records()[0]["result"], "failed")

    def test_doubtful_builds_are_not_stored(self) -> None:
        cases = {
            "already held libskia.a": lambda directory: (directory / "libskia.a").write_bytes(b"from before"),
            "changed while ninja ran": lambda _: self.tell_ninja("regenerate"),
            "dependency log is incomplete": lambda _: self.tell_ninja("stale"),
            "not files: ../../../source/none": lambda _: self.tell_ninja("phantom"),
        }
        for number, (reason, prepare) in enumerate(cases.items()):
            with self.subTest(reason):
                self.start(f"doubt{number}")
                directory = self.gn("a")
                prepare(directory)
                self.assertEqual(self.build(directory), 0)
                self.assertEqual(self.archives(), [])
                self.assertIn(reason, self.records()[0]["not_stored"])

    def test_a_missing_library_is_not_stored(self) -> None:
        build = skia_ninja.SkiaBuild(self.gn("a"), TARGETS)
        (build.directory / "libskia.a").write_bytes(b"skia")
        with self.assertRaisesRegex(skia_ninja.Problem, "no library for skparagraph"):
            skia_ninja.store_build(self.fake, build, skia_ninja.identify(build), self.root / "store", 1)

    def test_rust_skias_own_bindings_library_is_not_part_of_an_archive(self) -> None:
        directory = self.gn("a")
        for name in ("libskia.a", "libskia-bindings.a", "skia-bindings.lib", "skia.lib", "icudtl.dat", "bindings.rs"):
            (directory / name).touch()
        self.assertEqual(skia_ninja.library_names(directory), ["icudtl.dat", "libskia.a", "skia.lib"])

    def test_an_audit_compiles_and_compares(self) -> None:
        self.build(self.gn("a"))
        self.assertEqual(self.build(self.gn("b"), audit=True), 0)
        self.assertEqual(self.compiles(), 2)
        self.assertEqual(self.records()[1]["result"], "audited")
        self.tell_ninja("unstable")
        with contextlib.redirect_stderr(io.StringIO()) as errors:
            self.assertEqual(self.build(self.gn("c"), audit=True), 1)
        self.assertIn("libskia.a", errors.getvalue())
        self.assertEqual(self.records()[2]["wrong"], ["libskia.a", "libskparagraph.a"])

    def test_an_audit_ignores_only_compile_times(self) -> None:
        def library(stamp: int, code: bytes, big: bool = False, date: bytes = b"0") -> bytes:
            time = stamp.to_bytes(4, "little")
            # The machine and section count, or a bigobj's signature, version and machine.
            before = b"\0\0\xff\xff\x02\0\x64\x86" if big else b"\x64\x86\x01\0"
            data = before + time + code
            header = b"a.obj/".ljust(16) + date.ljust(12) + b"0".ljust(6) * 2 + b"644".ljust(8)
            member = header + str(len(data)).encode().ljust(10) + b"`\n" + data
            return b"!<arch>\n" + (member + b"\n" * (len(data) % 2)) * 2

        for big in (False, True):
            with self.subTest(big=big):
                plain = skia_ninja.without_timestamps(library(1, b"code", big))
                self.assertEqual(plain, skia_ninja.without_timestamps(library(99, b"code", big, b"1700000000")))
                self.assertNotEqual(plain, skia_ninja.without_timestamps(library(1, b"cod3", big)))
                self.assertEqual(len(plain), len(library(1, b"code", big)))
        self.assertEqual(skia_ninja.without_timestamps(b"icu data"), b"icu data")
        with self.assertRaises(skia_ninja.Problem):
            skia_ninja.without_timestamps(b"!<arch>\nnot a member")

    def test_other_command_lines_reach_ninja_unchanged(self) -> None:
        directory = self.gn("a")
        self.assertIsNone(skia_ninja.skia_build(["--version"]))
        self.assertIsNone(skia_ninja.skia_build(["-C", str(directory)]))
        self.assertIsNone(skia_ninja.skia_build(["-C", str(directory), "skparagraph"]))
        self.assertIsNone(skia_ninja.skia_build(["-C", str(directory), "-n", "skia"]))
        self.assertIsNone(skia_ninja.skia_build(["-C", str(self.tmp), "skia"]))
        self.assertEqual(skia_ninja.run(self.fake, self.root, False, ["-j1"]), 9)
        self.assertFalse((self.root / "builds.jsonl").exists())

    def test_programs_come_from_the_rules_that_compile(self) -> None:
        toolchain = (
            "rule link\n  command = clang++ ${ldflags}\n"
            "rule cc\n  command =  clang -MD ${in}\n"
            'rule asm\n  command = "C:/VS/bin/HostX64/x64/ml64.exe" /nologo ${in}\n'
            'rule cxx\n  command =  "C:/Program Files/LLVM/bin/clang-cl.exe" /nologo ${in}\n'
            'rule alink\n  command = python3 "/skia/gn/rm.py" "${out}" && ar rcs ${out}\n'
        )
        self.assertEqual(
            skia_ninja.tool_programs(toolchain),
            ["C:/Program Files/LLVM/bin/clang-cl.exe", "C:/VS/bin/HostX64/x64/ml64.exe", "ar", "clang"],
        )

    def test_the_report_names_each_build_and_keeps_only_what_the_job_used(self) -> None:
        self.build(self.gn("a"))
        old = self.archives()[0]
        (self.root / "builds.jsonl").unlink()
        self.assertEqual(self.report(), ("skia_ninja: 0 Skia builds\n", "stored=false\n"))

        self.build(self.gn("b"))
        text, output = self.report()
        self.assertIn("restored in", text)
        self.assertEqual(output, "stored=false\n")
        self.assertEqual(self.archives(), [old])

        (self.root / "builds.jsonl").unlink()
        self.build(self.gn("c", "-O3"))
        text, output = self.report()
        self.assertIn("compiled from source in", text)
        self.assertRegex(text, r"the closest archive differs in: ninja .*, ninja obj/skia\.ninja")
        self.assertEqual(output, "stored=true\n")
        self.assertEqual(len(self.archives()), 1)
        self.assertNotEqual(self.archives(), [old])

    def report(self) -> tuple[str, str]:
        output = self.tmp / "github-output"
        output.write_text("", encoding="utf-8")
        with mock.patch.dict(os.environ, GITHUB_OUTPUT=str(output)):
            with contextlib.redirect_stdout(io.StringIO()) as text:
                skia_ninja.report(self.root)
        return text.getvalue(), output.read_text(encoding="utf-8")


class ToolIdentityTest(unittest.TestCase):
    @unittest.skipUnless(os.name == "posix" and shutil.which("clang++"), "needs a clang on PATH")
    def test_clang_tells_its_version_and_search_directories(self) -> None:
        identity = skia_ninja.tool_identity("clang++")
        self.assertRegex(identity["version"][0], r"clang version \d+")
        self.assertIn("#include <...> search starts here:", identity["search"]["c++"])
        self.assertEqual(identity, skia_ninja.tool_identity("clang++"))

    def test_a_missing_tool_is_part_of_the_identity(self) -> None:
        self.assertEqual(skia_ninja.tool_identity("div-has-no-such-tool"), {"missing": True})


@unittest.skipUnless(shutil.which("rustc"), "needs rustc")
class StandInTest(unittest.TestCase):
    """The compiled executable, started by name as a build script starts it."""

    def test_the_stand_in_is_found_first_and_passes_everything_on(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            tmp = Path(temporary).resolve()
            fake = tmp / "ninja.py"
            fake.write_text(FAKE_NINJA, encoding="utf-8")
            executable = "ninja.exe" if os.name == "nt" else "ninja"
            (tmp / "real").mkdir()
            # The real ninja of this test is a stand-in too: for the fake above.
            subprocess.run(
                ["rustc", "--edition", "2021", "-o", str(tmp / "real" / executable), str(skia_ninja.STAND_IN_SOURCE)],
                env=dict(os.environ, SKIA_NINJA_COMMAND_LINE=f"{sys.executable}\n{fake}"),
                check=True,
            )
            github_path = tmp / "github-path"
            path = str(tmp / "real") + os.pathsep + os.environ["PATH"]
            with mock.patch.dict(os.environ, PATH=path, GITHUB_PATH=str(github_path)):
                stand_in = skia_ninja.install(tmp / "root", audit=False)
            self.assertEqual(github_path.read_text(encoding="utf-8"), f"{stand_in.parent}\n")
            # Installed twice, it still finds the real one.
            path = str(stand_in.parent) + os.pathsep + path
            with mock.patch.dict(os.environ, PATH=path):
                os.environ.pop("GITHUB_PATH", None)
                self.assertEqual(skia_ninja.install(tmp / "root", audit=False), stand_in)
                found = shutil.which("ninja")
                version = subprocess.run([found, "--version"], capture_output=True, text=True, check=True)
                other = subprocess.run([found, "-j1"])
            self.assertEqual(Path(found), stand_in)
            self.assertEqual(version.stdout, "1.13.0\n")
            self.assertEqual(other.returncode, 9)


if __name__ == "__main__":
    unittest.main()
